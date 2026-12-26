//! What a function is handed for a stream, its bytes and where it stands;
//! for a structure, its data; and for an array of structures, the list of
//! their data. The values are those that Kaitai gives, but for the instances
//! of a structure, which Kaitai reads when they are asked for. The plans are
//! run by the reference engine.

use std::sync::Arc;

use trame_core::contents::Shown;
use trame_core::found::Found;
use trame_core::json::json;
use trame_core::plan::{self, Arg, Functions};
use trame_testing::lowering::{library, lowered, numbered, refuses, unreads};
use trame_testing::tables::{bytes, table};

/// An argument, as the text that a function was handed it.
fn told(arg: &Arg) -> String {
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() };
    match arg {
        Arg::Bytes(bytes) => hex(bytes),
        Arg::Stream { bytes, pos } => format!("{}@{pos}", hex(bytes)),
        Arg::Tree(tree) => tree.to_json().replace('"', "'"),
        Arg::List(items) => {
            let items: Vec<String> = items.iter().map(told).collect();
            format!("[{}]", items.join(","))
        }
        other => format!("{other:?}"),
    }
}

/// `said` gives what it was handed as text, in place of the bytes that it
/// decodes, and the type `said`, which has no byte, is that text.
fn functions() -> Functions {
    let all = |args: &[Arg]| args.iter().map(told).collect::<Vec<_>>().join(" ");
    Functions::new()
        .with("said", move |args| {
            let told = all(args).into_bytes();
            Ok(Box::new(move |_: &[u8]| Ok(told.clone())))
        })
        // Nothing, whatever it is handed.
        .with("nothing", |_| Ok(Box::new(|_: &[u8]| Ok(Vec::new()))))
        .with_type("said", move |args| {
            let told = Found::text(&all(args));
            Ok(Box::new(move |_: &[u8]| Ok((0, told.clone()))))
        })
}

/// A description with these fields and types. `say: '(a, b)'` in a field is
/// one byte, whose value is what a function was handed for `a` and `b`.
fn described(rest: &str) -> String {
    let rest = rest.replace(
        "WORDS",
        "words: {seq: [{id: said, type: str, size-eos: true}]}",
    );
    let rest = rest.replace("say: '", "size: 1, type: words, process: 'said");
    format!("{{meta: {{id: t, endian: le, encoding: ASCII, ks-opaque-types: true}}, {rest}}}\n")
}

/// The data a description finds in these bytes, in so many steps, once
/// nothing is left unread.
fn within(source: &str, input: &[u8], most: u64) -> Result<String, plan::Error> {
    let lowered = Arc::new(lowered(source));
    assert_eq!(lowered.unread, [""; 0], "{source}");
    let shown = Shown::new(Arc::new(library(source)), Arc::clone(&lowered), Vec::new());
    let functions = functions().telling(Arc::new(shown));
    let (found, _, _) = plan::run_with(&lowered.plan, input, most, &functions);
    Ok(match found? {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    })
}

fn data(source: &str, input: &[u8]) -> String {
    within(source, input, plan::most_steps(input.len())).unwrap()
}

/// Holds a table of descriptions and bytes, each with the data. The first
/// cell is what changes in the description.
#[track_caller]
fn gives(rest: &str, lines: &str) {
    table(lines, |cells| {
        data(&described(&rest.replace('$', cells[0])), &bytes(cells[1]))
    });
}

/// The same, with what the functions were handed in place of the data, from
/// the first field to the last.
#[track_caller]
fn says(rest: &str, lines: &str) {
    table(lines, |cells| {
        let data = data(&described(&rest.replace('$', cells[0])), &bytes(cells[1]));
        let said: Vec<&str> = data
            .split(r#""said":""#)
            .skip(1)
            .map(|said| said.split('"').next().unwrap())
            .collect();
        if said.is_empty() {
            data
        } else {
            said.join(" | ")
        }
    });
}

#[test]
fn a_stream_is_its_bytes_and_where_it_stands() {
    says(
        "$",
        "
        # After the bytes that are decoded, and once all of a structure is read
        # for one that has a stream of its own.
        seq: [{id: n, type: u1}, {id: h, type: hdr, size: 3}, {id: x, say: '(_io, h._io)'}, {id: s, type: sub, size: 4}, {id: g, type: b3}, {id: c, say: '(_io)'}],
          types: {WORDS, hdr: {seq: [{id: v, type: u1}]}, sub: {seq: [{id: k, type: u1}, {id: x, say: '(_io, _parent._io, _root.h._io, k == 6 ? _io : _parent._io)'}]}}
          => 01020304050607080900 0b
          => 010203040506070809000b@5 020304@1 | 06070809@2 010203040506070809000b@9 020304@1 06070809@2 | 010203040506070809000b@11
        # An instance that is a stream is that stream.
        seq: [{id: k, type: u1}, {id: h, type: hdr, size: 2}, {id: x, say: '(own, cho, her)'}], instances: {own: {value: _io}, cho: {value: 'k == 6 ? _io : own'}, her: {value: h._io}},
          types: {WORDS, hdr: {seq: [{id: v, type: u1}]}} => 01020304 => 01020304@4 01020304@4 0203@1
        # A parameter that is one is handed on.
        seq: [{id: h, type: hdr, size: 3}, {id: p, type: par(h._io)}],
          types: {WORDS, hdr: {seq: [{id: v, type: u1}]}, par: {params: [{id: one, type: io}], seq: [{id: x, say: '(one, one.size)'}]}} => 01020304 => 010203@1 Int(3)
        ",
    );
    gives(
        "$",
        r#"
        # In the middle of a byte, it stands after it.
        seq: [{id: g, type: b3}, {id: a, type: said(_io)}, {id: rest, type: b5}, {id: x, say: '(_io)'}], types: {WORDS}
          => 010203 => {"g":0,"a":"010203@1","rest":0,"x":{"said":"010203@3"}}
        # Lists of streams.
        seq: [{id: h, type: hdr, size: 2}, {id: a, type: 'said([_io, h._io])'}, {id: x, say: '([[h._io], [_io, h._io]], _io)'}], types: {WORDS, hdr: {seq: [{id: v, type: u1}]}}
          => 010203 => {"h":{"v":1},"a":"[010203@2,0102@1]","x":{"said":"[[0102@1],[010203@3,0102@1]] 010203@3"}}
        "#,
    );
    // One that is not there is no match, unless a condition does not take it.
    says(
        "seq: [{id: n, type: u1}, {id: h, type: hdr, size: 1, if: n == 2}, {id: x, say: '($)'}], types: {WORDS, hdr: {seq: [{id: v, type: u1}]}}",
        "
        h._io => 020708 => 07@1
        => 010708 => no match
        n == 2 ? h._io : _io => 020708 => 07@1
        => 010708 => 010708@2
        # Nor is what is made of it, in a list or not.
        h.v + 1 => 020708 => Int(8)
        => 010708 => no match
        [h.v + 1, 300] => 020708 => [Int(8),Int(300)]
        => 010708 => no match
        n == 2 ? [h.v + 1, 300] : [n, 301] => 020708 => [Int(8),Int(300)]
        => 010708 => [Int(1),Int(301)]
        # What is said of a string stops at its first quote.
        [h.v.to_s, n.to_s] => 020708 => [Str(\\
        => 010708 => no match
        ",
    );
}

#[test]
fn a_stream_is_still_no_value() {
    // Where a plan needs a number, and of a list that holds something else.
    // Where it stands is asked, and refused where that is.
    refuses(
        &described("$"),
        "
        seq: [{id: a, size: _io}] => t/a: expr/a stream as a value
        seq: [{id: a, size: 1, process: 'said([_io, 1])'}] => t/a: process/argument that is of several sorts
        seq: [{id: p, type: par(_io)}], types: {par: {params: [{id: s, type: io}], seq: [{id: x, size: 1, process: said(s)}]}}
          => t/p: expr/place in a stream that is still read, asked from another structure
        ",
    );
    // What an instance with no position reads moves the stream.
    let beside =
        "t/w <- t/w: instance/with no position, beside an expression that asks where a stream is";
    unreads(
        &described(
            "seq: [{id: p, type: par}], instances: {w: {type: u1}}, types: {par: {seq: [{id: x, size: 1, process: 'said($)'}]}}",
        ),
        &format!(
            "_parent._io.size => all read\n_parent._io.pos => {beside}\n_parent._io => {beside}\n[_parent._io] => {beside}"
        ),
    );
}

#[test]
fn a_structure_is_its_data() {
    says(
        "$",
        "
        seq: [{id: h, type: hdr}, {id: x, say: '(h, h.inr, 3, h.a)'}, {id: y, say: '(h.a == 2 ? h : h2, h2, _root.h)'}], instances: {h2: {value: h}},
          types: {WORDS, hdr: {seq: [{id: a, type: u1}, {id: inr, type: inn}]}, inn: {seq: [{id: b, type: u1}, {id: c, type: str, size: 1}]}}
          => 0203 'A' 0506
          => {'a':2,'inr':{'b':3,'c':'A'}} {'b':3,'c':'A'} Int(3) Int(2) | {'a':2,'inr':{'b':3,'c':'A'}} {'a':2,'inr':{'b':3,'c':'A'}} {'a':2,'inr':{'b':3,'c':'A'}}
        # One that is still read is what was read before: neither the field that
        # the function is for, nor the structures that this field is in.
        seq: [{id: n, type: u1}, {id: h, type: hdr}, {id: s, type: sub}, {id: x, say: '(_root, s)'}], types: {
            WORDS, hdr: {seq: [{id: a, type: u1}]}, sub: {seq: [{id: k, type: u1}, {id: t, type: low}, {id: l, type: u1}]},
            low: {seq: [{id: m, type: u1}, {id: x, say: '(_parent, _parent._parent, _root, _root.h)'}]}}
          => 01020304050607
          => {'k':3} {'n':1,'h':{'a':2}} {'n':1,'h':{'a':2}} {'a':2}
             | {'n':1,'h':{'a':2},'s':{'k':3,'t':{'m':4,'x':{'said':'{'k':3} {'n':1,'h':{'a':2}} {'n':1,'h':{'a':2}} {'a':2}'}},'l':6}}
               {'k':3,'t':{'m':4,'x':{'said':'{'k':3} {'n':1,'h':{'a':2}} {'n':1,'h':{'a':2}} {'a':2}'}},'l':6}
        # Its instances are there once it is read.
        seq: [{id: n, type: u1}, {id: h, type: hdr}, {id: y, say: '(h, _root)'}], instances: {up: {value: n + 1}}, enums: {e: {2: two}}, types: {
            WORDS, hdr: {seq: [{id: a, type: u1, enum: e}, {id: b, type: b3}, {id: s, type: said(_parent)}, {id: x, say: '(_root.n)'}],
              instances: {twice: {value: b * 2 + _parent.n}, first: {pos: 0, type: u1}, gone: {pos: 9, type: u1}}}}
          => 0702600506
          => Int(7) | {'a':{'name':'two','value':2},'b':3,'s':'{'n':7}','x':{'said':'Int(7)'},'twice':13,'first':7}
             {'n':7,'h':{'a':{'name':'two','value':2},'b':3,'s':'{'n':7}','x':{'said':'Int(7)'},'twice':13,'first':7}}
        # A parameter that is one, or a list of them, is handed on.
        seq: [{id: h, type: hdr}, {id: pts, type: hdr, repeat: expr, repeat-expr: 2}, {id: p, type: 'par(h, pts, h)'}], types: {WORDS, hdr: {seq: [{id: a, type: u1}]},
            par: {params: [{id: one, type: hdr}, {id: all, type: 'hdr[]'}, {id: any, type: struct}], seq: [{id: x, say: '(one, all, all[1], any)'}]}}
          => 01020304 => {'a':1} [{'a':2},{'a':3}] {'a':3} {'a':1}
        ",
    );
    // A type that is not defined is handed one too.
    gives(
        "$",
        r#"
        seq: [{id: h, type: hdr}, {id: a, type: 'said(h, [h])'}, {id: s, type: sub}], types: {hdr: {seq: [{id: a, type: u1}]}, sub: {seq: [{id: b, type: u1}, {id: c, type: said(_parent)}]}}
          => 0102 => {"h":{"a":1},"a":"{'a':1} [{'a':1}]","s":{"b":2,"c":"{'h':{'a':1},'a':'{'a':1} [{'a':1}]'}"}}
        "#,
    );
}

#[test]
fn an_array_of_structures_is_the_list_of_their_data() {
    says(
        "$",
        "
        seq: [{id: h, type: hdr}, {id: pts, type: pt, repeat: expr, repeat-expr: 3},
            {id: x, say: '(pts, pts[1], pts.first, pts.last)'}, {id: y, say: '([h, h], [pts[2]], [pts, pts])'}, {id: z, say: '(pts[h.a], h.a == 1 ? pts[0] : h)'}],
          types: {WORDS, hdr: {seq: [{id: a, type: u1}]}, pt: {seq: [{id: q, type: u1}]}}
          => 01020406070809
          => [{'q':2},{'q':4},{'q':6}] {'q':4} {'q':2} {'q':6} | [{'a':1},{'a':1}] [{'q':6}] [[{'q':2},{'q':4},{'q':6}],[{'q':2},{'q':4},{'q':6}]] | {'q':4} {'q':2}
        # One that is still read has the elements before.
        seq: [{id: pts, type: pt, repeat: eos}], types: {WORDS, pt: {seq: [{id: q, type: u1}, {id: x, size: 0, type: words, process: 'said(_parent.pts, _parent, q)'}]}}
          => 0203
          => [] {'pts':[]} Int(2) | [{'q':2,'x':{'said':'[] {'pts':[]} Int(2)'}}] {'pts':[{'q':2,'x':{'said':'[] {'pts':[]} Int(2)'}}]} Int(3)
        ",
    );
}

#[test]
fn a_structure_that_is_not_there_is_no_match() {
    // Unless a condition does not take it. Neither is an element that the
    // array has not.
    says(
        "seq: [{id: n, type: u1}, {id: h, type: hdr, if: n == 2}, {id: pts, type: hdr, repeat: expr, repeat-expr: 2}, {id: x, say: '($)'}], types: {WORDS, hdr: {seq: [{id: a, type: u1}]}}",
        "
        h => 020708090a => {'a':7}
        => 010708090a => no match
        [h] => 010708090a => no match
        n == 2 ? h : pts[1] => 010708090a => {'a':8}
        pts[n - 1] => 010708090a => {'a':7}
        pts[n + 1] => 010708090a => no match
        pts[n - 2] => 010708090a => no match
        pts[2] => 010708090a => no match
        pts[-1] => 010708090a => no match
        ",
    );
}

#[test]
fn a_structure_of_one_type_of_a_choice_is_handed_as_the_one_that_was_read() {
    says(
        "$",
        "
        seq: [{id: n, type: u1}, {id: one, type: pick(n)}, {id: all, type: {switch-on: _index % 2, cases: {0: hdr, 1: sub}}, repeat: expr, repeat-expr: 3}, {id: far, type: par(one.is)}],
          types: {
            WORDS, hdr: {seq: [{id: a, type: u1}]}, sub: {seq: [{id: b, type: u1}, {id: s, type: said(_parent)}]},
            pick: {params: [{id: n, type: u1}], seq: [{id: is, type: {switch-on: n, cases: {1: hdr, 2: sub, 3: hdr}}}, {id: x, say: '(is)'}]},
            par: {params: [{id: of, type: struct}], seq: [{id: x, say: '(of, _parent.all, _root.all[1], _root.one.is)'}]}}
          => 0105060708090a
          # The second element was handed all that was read before it.
          => {'a':5} | {'a':5} [{'a':7},{'b':8,'s':'{'n':1,'one':{'is':{'a':5},'x':{'said':'{'a':5}'}},'all':[{'a':7}]}'},{'a':9}]
             {'b':8,'s':'{'n':1,'one':{'is':{'a':5},'x':{'said':'{'a':5}'}},'all':[{'a':7}]}'} {'a':5}
        # Nothing of the structure around the first one is read yet.
        => 0205060708090a
          => {'b':5,'s':'{}'} | {'b':5,'s':'{}'} [{'a':7},{'b':8,'s':'{'n':2,'one':{'is':{'b':5,'s':'{}'},'x':{'said':'{'b':5,'s':'{}'}'}},'all':[{'a':7}]}'},{'a':9}]
             {'b':8,'s':'{'n':2,'one':{'is':{'b':5,'s':'{}'},'x':{'said':'{'b':5,'s':'{}'}'}},'all':[{'a':7}]}'} {'b':5,'s':'{}'}
        # The one of no case is not read.
        => 040506070809 => no match
        ",
    );
}

/// A rule is told that it is read ahead only where one is.
#[test]
fn a_function_makes_no_rule_be_told_more_than_it_needs() {
    let params = |far: &str| {
        let lowered = lowered(&described(&format!(
            "seq: [{{id: k, type: kid}}, {{id: z, type: hdr}}], types: {{hdr: {{seq: [{{id: a, type: u1}}, {{id: x, size: 1, process: 'said(_parent.k)'}}]}}, kid: {{seq: [{{id: b, type: u1}}], instances: {{far: {{pos: {far}, type: u1}}}}}}}}"
        )));
        let params = lowered.plan.rules.iter().map(|rule| rule.params);
        params.collect::<Vec<_>>()
    };
    assert_eq!(params("2"), [0, 1, 1, 1]);
    assert_eq!(params("_root.z.a"), [0, 2, 3, 2]);
}

/// What a rule recorded is dropped when it read ahead: where its structure
/// was is then nowhere. What it hands to a function is not then what it is
/// once all is read.
#[test]
fn a_structure_that_is_read_later_is_left_out() {
    unreads(
        &described("seq: [{id: k, type: kid}, {id: z, type: hdr}, {id: k_too, type: kid}], types: {WORDS, hdr: {seq: [{id: a, type: u1}, {id: x, size: 1, process: 'said(_parent.k)'}]}, kid: {seq: [{id: b, type: u1}], instances: {far: {pos: $}}}}"),
        "
        0, size: 1, process: 'said(_root.z)' => t::kid/far <- t/k: expr/a structure that is read later or read again, handed
        '_root.z.x[0]', type: u1 => t::kid/far <- t/k: expr/a value of what hands a structure to a function, read ahead or again
        # Placed by what the function does not make, it is read.
        _root.z.a, type: u1 => all read
        ",
    );
    // A type that is not defined says itself where it ends.
    unreads(
        &described("seq: [{id: k, type: kid}, {id: z, type: hdr}], types: {hdr: {seq: [{id: s, type: said(_parent.k)}, {id: a, type: u1}]}, kid: {seq: [{id: b, type: u1}], instances: {far: {pos: $}}}}"),
        "
        _root.z.a, type: u1 => t::kid/far <- t/k: expr/a value of what hands a structure to a function, read ahead or again
        ",
    );
}

#[test]
fn an_instance_that_is_a_structure_is_read_when_it_is_handed() {
    says(
        "seq: [{id: n, type: u1}, {id: p, type: par}, {id: x, say: '($, all, all[1])'}],
         instances: {far: {pos: 3, type: hdr}, all: {pos: 3, type: hdr, repeat: expr, repeat-expr: 2}, gone: {pos: 5, type: hdr, if: n == 2}},
         types: {WORDS, hdr: {seq: [{id: a, type: u1}]}, par: {seq: [{id: x, say: '(_parent.far, _root.all)'}]}}",
        "
        far => 0102030405 => {'a':4} [{'a':4},{'a':5}] | {'a':4} [{'a':4},{'a':5}] {'a':5}
        # Neither is there when the second element is past the end.
        => 01020304 => no match
        # One that is not read is handed no more than a field.
        gone => 020203040506 => {'a':4} [{'a':4},{'a':5}] | {'a':6} [{'a':4},{'a':5}] {'a':5}
        => 010203040506 => no match
        ",
    );
}

/// What reads a type that is not defined gives data that a function may be
/// handed too, as part of a structure.
#[test]
fn what_a_type_that_is_not_defined_gave_is_part_of_the_data() {
    says(
        "$",
        "
        seq: [{id: h, type: hdr}, {id: x, say: '(h)'}], types: {WORDS, hdr: {seq: [{id: o, type: said(1)}, {id: a, type: u1}]}} => 0102 => {'o':'Int(1)','a':1}
        # By itself, of another structure, in an array, and one of a choice.
        seq: [{id: a, type: said(1)}, {id: all, type: said(_index), repeat: expr, repeat-expr: 2}, {id: h, type: hdr}, {id: one, type: {switch-on: h.a, cases: {2: said(2), 3: hdr}}},
            {id: x, say: '(a, all, all[1], h.o, one)'}], types: {WORDS, hdr: {seq: [{id: a, type: u1}, {id: o, type: 'said(_root.a, a)'}]}}
          => 0200 => 'Int(1)' ['Int(0)','Int(1)'] 'Int(1)' ''Int(1)' Int(2)' 'Int(2)'
        # One that is not read.
        seq: [{id: n, type: u1}, {id: gone, type: said(3), if: n == 3}, {id: x, say: '(gone)'}], types: {WORDS} => 0307 => 'Int(3)'
        => 0207 => no match
        ",
    );
}

/// Putting data together takes steps: a function that is handed all that was
/// read, for each element, ends the run and not the patience of who waits.
#[test]
fn what_is_handed_over_and_over_ends_the_run() {
    let source = described(
        "seq: [{id: pts, type: pt, repeat: eos}], types: {pt: {seq: [{id: q, type: u1}, {id: x, size: 0, process: nothing(_root)}]}}",
    );
    assert_eq!(data(&source, &[7; 40]).matches("\"q\":7").count(), 40);
    let most = 200_000;
    assert_eq!(
        within(&source, &[7; 2_000], most),
        Err(plan::Error::TooManySteps { most })
    );
}

/// What a structure computes is held with what was read of it, and takes as
/// many steps: here numbers of the plan, in a structure that is handed.
#[test]
fn what_a_structure_computes_takes_steps_where_it_is_handed() {
    let fewest = |handed: &str, numbers: usize| {
        let numbers = numbered(0..numbers, ", ", "v#: {value: q + 0x1000#}");
        let source = described(&format!(
            "seq: [{{id: p, type: pt}}, {{id: x, size: 0, process: nothing({handed})}}], types: {{pt: {{seq: [{{id: q, type: u1}}], instances: {{{numbers}}}}}}}",
        ));
        let (mut too_few, mut enough) = (0, 1 << 12);
        while too_few + 1 < enough {
            let most = (too_few + enough) / 2;
            match within(&source, &[7], most) {
                Ok(_) => enough = most,
                Err(_) => too_few = most,
            }
        }
        enough
    };
    let more = |handed| fewest(handed, 30) - fewest(handed, 1);
    assert!(more("p") > more("1"));
}
