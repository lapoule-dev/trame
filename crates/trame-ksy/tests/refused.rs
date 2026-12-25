//! The descriptions that Kaitai's compiler refuses, of its own test suite,
//! are refused here too: where each says its fault is, for what it is, and
//! in our words. The descriptions that mean something are not.
//!
//! The first lines of each file of `formats_err` say what the compiler
//! tells: a file, a place in it, and an error or a warning. The place and
//! whether it refuses are compared with those; the words are ours, and are
//! written below.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use trame_ksy::check::{Fault, Refused, check_alone, check_from};
use trame_ksy::gallery::ksy_files;
use trame_ksy::load::{LoadError, load_from};
use trame_testing::directory::Directory;
use trame_testing::files::{gallery, kaitai};
use trame_testing::inputs::together;
use trame_testing::tables::table;

/// Something told of a description: its file, its place, and whether it is
/// only a warning.
type Told = (String, String, bool);

/// What the first lines of a file state.
fn stated(source: &str) -> BTreeSet<Told> {
    let mut told = BTreeSet::new();
    let mut at: Option<(String, String)> = None;
    for line in source.lines().map_while(|line| line.strip_prefix('#')) {
        let line = line.trim();
        if let Some((file, place)) = line.split_once(".ksy:") {
            // `name.ksy: /way/of/keys:`, or `name.ksy:line:column:`.
            let place = place.trim().trim_end_matches(':');
            at = Some((format!("{file}.ksy"), as_written(place)));
        } else if let Some((file, place)) = at.clone() {
            let warning = line.starts_with("warning: ");
            if warning || line.starts_with("error: ") {
                told.insert((file, place, warning));
            }
        }
    }
    told
}

/// A place with its cases as a description writes them: the compiler shows
/// the tree of the expression.
fn as_written(place: &str) -> String {
    let case = |part: &str| {
        let inside = |start: &str, end: &str| part.strip_prefix(start)?.strip_suffix(end);
        let text = inside("Str(", ")").map(|text| format!("\"{text}\""));
        let bare = inside("IntNum(", ")")
            .or(inside("Bool(", ")"))
            .or(inside("Name(identifier(", "))"));
        text.or(bare.map(str::to_string))
            .unwrap_or_else(|| part.to_string())
    };
    place.split('/').map(case).collect::<Vec<_>>().join("/")
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_str().unwrap().to_string()
}

/// What is told of a description, and the words for it.
fn found(file: &Path, dirs: &[PathBuf]) -> (BTreeSet<Told>, Vec<String>) {
    let faults = match check_from(file, dirs) {
        Ok(checked) => checked.warnings,
        Err(Refused::Faults { faults, .. }) => {
            assert!(
                !faults.is_empty() && !faults.iter().any(|fault| fault.warning),
                "{}",
                file.display()
            );
            faults
        }
        Err(Refused::Load { error, at }) => {
            let told = (name(&error.file), at.unwrap_or_default(), false);
            return (
                BTreeSet::from([told]),
                vec![format!("{}: {}", error.error.construct, error.error.msg)],
            );
        }
    };
    let told = |fault: &Fault| {
        let place = fault
            .at
            .clone()
            .unwrap_or_else(|| format!("{}:{}", fault.line, fault.column));
        (name(&fault.file), place, fault.warning)
    };
    (
        faults.iter().map(told).collect(),
        faults.iter().map(|one| one.said.clone()).collect(),
    )
}

/// The suite does not know yet what the compiler should say of it.
const NOT_STATED: &str = "expr_sizeof_value_dynamic3";

/// What is told of each, in our words. `$` stands for the name of the
/// description, and two others for how these end.
const SAID: &str = "
attr_bad_id => `BAD` NOT A NAME
attr_bad_if => a boolean is wanted, and this is a whole number
attr_bad_if2 => a boolean is wanted, and this is a whole number
attr_bad_key => no such key goes here
attr_bad_pad_right_neg => a number from 0 to 255 is wanted, and this is `-1`
attr_bad_pad_right_over_255 => a number from 0 to 255 is wanted, and this is `256`
attr_bad_size => a whole number is wanted, and this is a string
attr_bad_size_str => a whole number is wanted, and this is a string
attr_bad_terminator_neg => a number from 0 to 255 is wanted, and this is `-1`
attr_bad_terminator_over_255 => a number from 0 to 255 is wanted, and this is `256`
attr_bad_to_string => a string is wanted, and this is a whole number
attr_bad_valid_any_of => a whole number is not compared with a boolean
attr_bad_valid_eq_long => a whole number is not compared with a string
attr_bad_valid_eq_short => a whole number is not compared with a string
attr_bad_valid_expr => a boolean is wanted, and this is a whole number
attr_bad_valid_in_enum_false => only `true` says something here: leave the key out
attr_bad_valid_in_enum_no_enum => the field has no enum for its value to be in
attr_bad_valid_range => a whole number is not compared with a boolean | a whole number is not compared with a string
attr_bad_valid_repeat_eq_short => a whole number is not compared with a list of whole numbers
attr_int_wo_default_endian => nothing says the byte order of this number
attr_invalid_repeat_expr => a whole number is wanted, and this is a string
attr_invalid_repeat_until => a boolean is wanted, and this is a whole number
attr_invalid_switch_eq => a whole number is not compared with a string
attr_invalid_switch_inner => a whole number is wanted, and this is a boolean
encoding_meta_bad => no encoding is known by the name `foo`
encoding_meta_warnings => the encoding `iso-8859-1` is usually named `ISO-8859-1` | the encoding `uS-ascII` is usually named `ASCII`
encoding_str_bad => no encoding is known by the name `invalid1` | no encoding is known by the name `invalid2`
encoding_str_missing => nothing says the encoding of this string | nothing says the encoding of this string | nothing says the encoding of this string
encoding_str_warnings => the encoding `utF-8` is usually named `UTF-8` | the encoding `latin1` is usually named `ISO-8859-1` | the encoding `iSo-8859-1` is usually named `ISO-8859-1` | the encoding `ISo8859-1` is usually named `ISO-8859-1`
enum_bad_type_inst_value => an enum names whole numbers, and this is a float
enum_bad_type_seq_bytes => an enum names whole numbers, and this is bytes
enum_bad_type_seq_usertype => an enum names whole numbers, and this is a structure of the type `$::dummy`
enum_member_name_bad => `101dogs` NOT A NAME
enum_member_name_dup => `cat` is already the name of /enums/animal/1
enum_name_bad => `&aa` NOT A NAME
enum_unknown_inst_value => no enum has the name `animal`
enum_unknown_seq => no enum has the name `animal`
enum_unquoted_null => a name is wanted, and nothing is there
expr_bad_id_inst_value => `BAD` NOT A NAME
expr_bad_id_size => `BAD` NOT A NAME
expr_bad_not => `not` takes a boolean, and is given a whole number
expr_broken_inst_value => `1 *` is no expression: unexpected end of expression at offset 3
expr_broken_kind_str_unclosed => `\"hello ` is no expression: unterminated string at offset 0
expr_broken_kind_unbalanced => `(1 + 5` is no expression: expected `)` at offset 6
expr_broken_kind_wrong_and => `foo == 1 && bar == 2` is no expression: unexpected token at offset 10
expr_broken_switch_cases => `^AHEM` is no expression: unexpected token at offset 0
expr_broken_switch_on => `42/` is no expression: unexpected end of expression at offset 3
expr_broken_switch_params_call => `really(`: a parenthesis is not closed
expr_broken_valid_eq_long => `1 *` is no expression: unexpected end of expression at offset 3
expr_broken_valid_eq_short => `1 *` is no expression: unexpected end of expression at offset 3
expr_bytes_to_s_arg0 => `to_s` of bytes takes a string, and is given nothing
expr_bytes_to_s_arg2 => `to_s` of bytes takes a string, and is given a string, a string
expr_bytes_to_s_dynamic_encoding => `to_s` takes the name of an encoding as it is written, not worked out
expr_bytes_to_s_type => `to_s` of bytes takes a string, and is given a whole number
expr_cast_type_unknown => no type has the name `bar`
expr_compare_enum => two values of the enum `animal` are equal or not, and in no order
expr_compare_enum2 => a value of the enum `animal` is not compared with a whole number
expr_enum_member_unknown => no value of the enum `animal` has the name `hat`
expr_enum_unknown => no enum has the name `unknown_enum`
expr_field_unknown_endian_switch_cases => `qux` NO MEMBER
expr_field_unknown_endian_switch_on => `qux` NO MEMBER
expr_field_unknown_if_inst_pos => `bar` NO MEMBER
expr_field_unknown_if_inst_value => `bar` NO MEMBER
expr_field_unknown_if_seq => `bar` NO MEMBER
expr_field_unknown_inst_value_enum => `bar` NO MEMBER
expr_field_unknown_params_call => `bar` NO MEMBER
expr_field_unknown_switch_cases => `ahem` NO MEMBER
expr_field_unknown_switch_on => `bar` NO MEMBER
expr_field_unknown_switch_params_call => `bar` NO MEMBER
expr_field_unknown_valid_any_of => `bar` NO MEMBER | `qux` NO MEMBER
expr_field_unknown_valid_eq_long => `bar` NO MEMBER
expr_field_unknown_valid_eq_short => `bar` NO MEMBER
expr_field_unknown_valid_expr => `bar` NO MEMBER
expr_field_unknown_valid_range => `bar` NO MEMBER | `qux` NO MEMBER
expr_sizeof_value_dynamic1 => no size is known for the type `$` before a file is read
expr_sizeof_value_dynamic2 => no size is known for bytes before a file is read
expr_sizeof_value_dynamic3 => no size is known for a list of whole numbers before a file is read
expr_unknown_method1 => there is no `frobnicate` of a list of whole numbers
expr_unknown_method2 => there is no `frobnicate` of a list of whole numbers
id_clash_params_vs_inst_pos => `foo` is already the name of /params/0/id
id_clash_params_vs_inst_value => `bar` is already the name of /params/1/id
id_clash_params_vs_seq => `foo` is already the name of /params/1/id
id_clash_seq_vs_inst_pos => `foo` is already the name of /seq/0/id
id_clash_seq_vs_inst_value => `bar` is already the name of /seq/1/id
id_dup_params => `foo` is already the name of /params/0/id
id_dup_seq => `foo` is already the name of /seq/0/id
instance_name_bad => `_meh` NOT A NAME
instance_pos_bad => a whole number is wanted, and this is a string
instance_value_null => an expression is wanted, and nothing is there
instance_value_with_size => a value that is worked out is not read: this does not go with it
instance_value_with_type => a value that is worked out is not read: this does not go with it
io_on_bytes => there is no `_io` of bytes
many_type_validator => a boolean is wanted, and this is a whole number | two values of the enum `animal` are equal or not, and in no order
meta_bad_bit_endian => `le` or `be` is wanted, and this is `bad`
meta_bad_endian => `le`, `be` or a switch is wanted, and this is `bad`
meta_bad_endian_cases => `le` or `be` is wanted, and this is `bad`
meta_bad_id => `meta with space` NOT A NAME
meta_bad_id2 => `_internal` NOT A NAME
meta_bad_id3 => `all_good_but_ñòńłåƫïȵ` NOT A NAME
meta_bad_key => no such key goes here
meta_bad_ks_version => a version, as `0.9` or `0.10.1`, is wanted, and this is `0.7f`
meta_high_ks_version => version 99.99.99 of the language is wanted, and trame follows it to 0.12
meta_imports_abs_unknown => import/not found: /unknown_absolute_name
meta_imports_null => a list is wanted, and nothing is there
meta_imports_rel2 => import/not found: unknown_relative_name
meta_imports_rel_unknown => import/not found: unknown_relative_name
meta_low_ks_version => there is no version before 0.6 to want, and this is 0.1, which `0.10` is without quotes
meta_no_id => a description names itself, and there is no `id`
meta_not_map => a mapping is wanted, and this is `123`
nav_parent_multi => there is no `len_body` of a structure of no known type
nav_parent_multi_one_unused => there is no `len_body` of a structure of no known type
nav_parent_unused => there is no `len_body` of a structure of no known type
nav_parent_unused_import => there is no `len_body` of a structure of no known type
params_bad_id => `BAD` NOT A NAME
params_call_bad_type_subtype_import => the parameter `has_trailer` takes a boolean, and is given a float
params_call_bad_type_subtype_local => the parameter `has_trailer` takes a boolean, and is given a float
params_call_bad_type_top_import => the parameter `has_trailer` takes a boolean, and is given a float
params_call_bad_type_top_local => the parameter `has_trailer` takes a boolean, and is given a float
params_call_malformed => the type has 2 parameters, and is given 1
params_call_too_many_subtype_import => the type has 2 parameters, and is given 3
params_call_too_many_subtype_local => the type has 2 parameters, and is given 3
params_call_too_many_top_import => the type has 2 parameters, and is given 3
params_call_too_many_top_local => the type has 2 parameters, and is given 3
params_def_subtype_imported =>
params_def_top_imported =>
params_def_type_unknown => no type has the name `bar`
repeat_bad => `expr`, `eos` or `until` is wanted, and this is `bad`
repeat_incompatible1 => this goes with `repeat: until` alone
repeat_incompatible2 => this goes with `repeat-expr`, and there is none
repeat_incompatible3 => this goes with `repeat: expr` alone
repeat_wo_expr => this goes with `repeat-expr`, and there is none
repeat_wo_repeat => this goes with `repeat: until` alone
repeat_wo_until => this goes with `repeat-until`, and there is none
seq_not_array => a list is wanted, and this is `foo`
style_bad_len_inst_pos => `size_of_foo` is the size of `foo`, which the name `len_foo` would say
style_bad_len_inst_value => `size_of_foo` is the size of `foo`, which the name `len_foo` would say
style_bad_len_seq => `size_of_foo` is the size of `foo`, which the name `len_foo` would say
style_bad_num_inst_pos => `size_of_foo` is the count of `foos`, which the name `num_foos` would say
style_bad_num_inst_value => `size_of_foo` is the count of `foos`, which the name `num_foos` would say
style_bad_num_seq => `size_of_foo` is the count of `foos`, which the name `num_foos` would say
switch_cases_array => a word for a key is wanted, and this is a list
switch_cases_invalid => a mapping is wanted, and this is `foo`
switch_cases_malformed_quoting2 => `AHEM` NOT A NAME
switch_invalid_key => no such key goes here
switch_no_cases => a switch has `cases`, and there is none
switch_no_switch_on => a switch has `switch-on`, and there is none
top_empty => a mapping is wanted, and nothing is there
top_num => a mapping is wanted, and this is `1234`
top_str => a mapping is wanted, and this is `blah`
type_invalid => the name of a type, or a switch, is wanted, and this is a list
type_name_bad => `2foo` NOT A NAME
type_unknown => no type has the name `some_unknown_name`
type_unknown_many => no type has the name `some_unknown_name` | no type has the name `also_unknown_name` | no enum has the name `unknown_enum`
type_unknown_switch => no type has the name `some_unknown_name`
yaml_1 => mapping values are not allowed in this context
yaml_dup_keys => the key `seq` is already on line 6
";
const NOT_A_NAME: &str = "is not a name: a small letter, then small letters, digits and `_`";
const NO_MEMBER: &str = "is no field, parameter or instance of the type `$`";

#[test]
fn each_description_that_kaitai_refuses_is_refused_where_it_says() {
    let Some(refused) = kaitai().map(|suite| suite.join("formats_err")) else {
        return;
    };
    let dirs = [refused.clone()];
    let files = ksy_files(&refused).unwrap();
    let (at, count) = (Cell::new(0), Cell::new(0));
    // Those that are not refused, as the compiler does not refuse them.
    let let_through = RefCell::new(Vec::new());
    table(SAID, |cells| {
        let file = &files[at.replace(at.get() + 1)];
        let id = file.file_stem().unwrap().to_str().unwrap().to_string();
        assert_eq!(id, cells[0], "no words for it, or no such file");
        let mut states = stated(&fs::read_to_string(file).unwrap());
        if id == NOT_STATED {
            assert_eq!(states, BTreeSet::new(), "{id}: it is stated now");
            states.insert((
                format!("{id}.ksy"),
                "/instances/body_sizeof/value".to_string(),
                false,
            ));
        }
        let (finds, said) = found(file, &dirs);
        if finds != states {
            return format!("{states:?} stated, {finds:?} told: {said:?}");
        }
        match check_from(file, &dirs) {
            Err(_) => count.set(count.get() + 1),
            Ok(_) => let_through.borrow_mut().push(id.clone()),
        }
        let said = said
            .join(" | ")
            .replace(NOT_A_NAME, "NOT A NAME")
            .replace(&NO_MEMBER.replace('$', &id), "NO MEMBER");
        said.replace(&format!("`{id}`"), "`$`")
            .replace(&format!("`{id}::"), "`$::")
    });
    assert_eq!((files.len(), at.get(), count.get()), (156, 156, 144));
    // It warns of the names of their encodings, and of the names of their
    // fields, which its style guide would have say what they count. Nothing is
    // wrong with the last two: others import them, and are wrong.
    let expected = "
encoding_meta_bad encoding_meta_warnings encoding_str_bad encoding_str_warnings params_def_subtype_imported params_def_top_imported
style_bad_len_inst_pos style_bad_len_inst_value style_bad_len_seq style_bad_num_inst_pos style_bad_num_inst_value style_bad_num_seq";
    assert_eq!(
        let_through.into_inner(),
        expected.split_whitespace().collect::<Vec<_>>()
    );
}

#[test]
fn no_description_that_means_something_is_refused() {
    let refused_of = |root: &Path, dirs: &[PathBuf]| {
        let files = ksy_files(root).unwrap();
        let refused = together(&files, |file| {
            check_from(file, dirs).err().map(|why| why.to_string())
        });
        (
            files.len(),
            refused.into_iter().flatten().collect::<Vec<_>>(),
        )
    };
    let Some(gallery) = gallery() else { return };
    assert_eq!(
        refused_of(&gallery, std::slice::from_ref(&gallery)),
        (194, Vec::new())
    );
    let Some(suite) = kaitai().map(|suite| suite.join("formats")) else {
        return;
    };
    let dirs = [suite.join("ks_path"), gallery, suite.clone()];
    assert_eq!(refused_of(&suite, &dirs), (339, Vec::new()));
}

/// The time that reading the gallery takes, with the check and without it.
/// It passes whatever it finds: a machine that does something else is slow.
///
/// ```sh
/// cargo test --release -p trame-ksy --test refused -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measure, for a build with optimisations"]
fn how_long_the_check_of_the_gallery_takes() {
    let Some(gallery) = gallery() else { return };
    let files = ksy_files(&gallery).unwrap();
    let dirs = [gallery];
    let time = |run: &dyn Fn(&Path)| {
        let once = |_| {
            let start = Instant::now();
            files.iter().for_each(|file| run(file));
            start.elapsed()
        };
        (0..5).map(once).min().unwrap()
    };
    let read = time(&|file| drop(load_from(file, &dirs)));
    let checked = time(&|file| drop(check_from(file, &dirs)));
    println!(
        "{} descriptions, the least of 5: read in {read:?}, read and checked in {checked:?}",
        files.len()
    );
}

/// What is told of one description, each line with neither the directory nor
/// the name of the file.
fn lines(source: &str) -> Vec<String> {
    let dir = Directory::of("");
    dir.write("t.ksy", source);
    let file = dir.join("t.ksy");
    let told = match check_from(&file, &[&dir]) {
        Ok(checked) => checked.warnings.iter().map(Fault::to_string).collect(),
        Err(refused) => refused.to_string(),
    };
    let start = format!("{}: ", file.display());
    told.lines()
        .map(|line| line.strip_prefix(&start).unwrap_or(line).to_string())
        .collect()
}

/// Holds what is told of a description, with a cell of the table where it has
/// a `$`: `fine` when nothing is.
#[track_caller]
fn tells(source: &str, rows: &str) {
    table(rows, |cells| {
        match &lines(&source.replace('$', cells[0]))[..] {
            [] => "fine".into(),
            told => told.join(" | ").replace(NOT_A_NAME, "NOT A NAME"),
        }
    });
}

#[test]
fn the_text_is_looked_at_whole_and_each_fault_has_its_line() {
    // Each line says what is told of it.
    let source = "\
meta:
  id: t
  endian: [le] #/meta/endian: `le`, `be` or a switch is wanted, and this is a list
  ks-debug: maybe #/meta/ks-debug: `true` or `false` is wanted, and this is `maybe`
  -tool: {any: thing}
foo: 1 #/foo: no such key goes here
params:
  - id: 1st #/params/0/id: `1st` NOT A NAME
    type: #/params/0/type: the name of a type is wanted, and nothing is there
    size: 1 #/params/0/size: no such key goes here
seq:
  - blob #/seq/0: a mapping is wanted, and this is `blob`
  - {id: a, contents: [1, ~]} #/seq/1/contents/1: a byte or a string is wanted, and nothing is there
  - {id: a, contents: [{a: b}]} #/seq/2/contents/0: a byte or a string is wanted, and this is a mapping
  - id: b
    type: 'x::Y' #/seq/3/type: `x::Y` is not the name of a type
    enum: [1] #/seq/3/enum: the name of an enum is wanted, and this is a list
    encoding: #/seq/3/encoding: the name of an encoding is wanted, and nothing is there
  - id: c
    size-eos: maybe #/seq/4/size-eos: `true` or `false` is wanted, and this is `maybe`
    process: xor(1, 2) #/seq/4/process: `xor` takes one value, and is given 2
    valid: [] #/seq/4/valid: an expression, or a mapping, is wanted, and this is a list
  - id: d
    type: u1
    valid:
      any-of: {a: 1} #/seq/5/valid/any-of: a list is wanted, and this is a mapping
      than: 2 #/seq/5/valid/than: no such key goes here
  - id: e
    type: x(1, )
    process: Fx(1 +) #/seq/6/process: `1 +` is no list of values: unexpected token at offset 3
  - {id: f, size: 1, process: 'x(1, )'} #/seq/7/process: `1, `: nothing is after the last comma
instances:
  v:
    value: 1
    if: #/instances/v/if: an expression is wanted, and nothing is there
    pos: 3 #/instances/v/pos: a value that is worked out is not read: this does not go with it
types: #/types: a mapping is wanted, and this is a list
  - x
enums:
  e:
    one: a #/enums/e/one: an enum names whole numbers, and this is none
    2: {id: b, name: c} #/enums/e/2/name: no such key goes here
    3: {doc: c} #/enums/e/3: a value of an enum has a name, and there is no `id`
    4: [d] #/enums/e/4: a name is wanted, and this is a list
";
    let told = (1..)
        .zip(source.lines())
        .filter_map(|(at, line)| Some(format!("line {at}: {}", line.split_once(" #")?.1)));
    let told: Vec<String> = told
        .map(|one| one.replace("NOT A NAME", NOT_A_NAME))
        .collect();
    assert_eq!(lines(source), told);
    // A key is written once, whatever its form.
    let twice = "meta: {id: t}\nenums:\n  e:\n    1: a\n    0x1: b\n    '1': c\n-tool:\n  - a: 1\n    b: 1\n    a: 2\n";
    let told = [
        "line 5, column 5: the key `0x1` is already on line 4",
        "line 10, column 5: the key `a` is already on line 8",
    ];
    assert_eq!(lines(twice), told);
}

#[test]
fn what_the_keys_of_a_field_say_together_is_looked_at() {
    tells(
        "meta: {id: t}\nenums: {e: {1: one}}\nseq:\n  - {id: a, $}\n",
        "
        size: 1 => fine
        size-eos: true => fine
        terminator: 0 => fine
        contents: ab => fine
        type: str, size: 1, encoding: ASCII => fine
        type: strz, encoding: ASCII => fine
        size: 1, size-eos: false => fine
        type: u1, repeat: eos => fine
        type: u1, repeat: expr, repeat-expr: 2 => fine
        type: u1, repeat: until, repeat-until: _ == 0 => fine
        doc: x => line 4: /seq/0: nothing says how long these bytes may be: `size`, `size-eos` or `terminator`
        size-eos: false => line 4: /seq/0: nothing says how long these bytes may be: `size`, `size-eos` or `terminator`
        type: str, encoding: ASCII => line 4: /seq/0: nothing says how long this string may be: `size`, `size-eos` or `terminator`
        # Nothing more is told of a field that has a fault already.
        foo: x => line 4: /seq/0/foo: no such key goes here
        size: 1, size-eos: true => line 4: /seq/0: `size` and `size-eos` both say where these bytes end
        type: str, size: 1, size-eos: true, encoding: ASCII => line 4: /seq/0: `size` and `size-eos` both say where this string ends
        type: u1, repeat: eos, repeat-until: 'true' => line 4: /seq/0/repeat-until: this goes with `repeat: until` alone
        # Something that is only said when it is.
        type: u1, enum: e, valid: {in-enum: true} => fine
        type: u1, enum: e, valid: {in-enum: false} => line 4: /seq/0/valid/in-enum: only `true` says something here: leave the key out
        type: u1, enum: e, valid: {in-enum: no} => line 4: /seq/0/valid/in-enum: only `true` says something here: leave the key out
        type: u1, enum: e, valid: {in-enum: Off} => line 4: /seq/0/valid/in-enum: only `true` says something here: leave the key out
        # A word of YAML for true.
        size-eos: yes => fine
        # Kaitai takes this, or may: what the importer alone refuses is said by
        # it, and nothing is told of the place but the line.
        type: u1, valid: {any-of: 1} => line 4: valid/any-of: a sequence is expected
        ",
    );
}

#[test]
fn a_number_that_starts_with_a_zero_is_the_one_that_yaml_reads() {
    // It is no expression that is wrong, whatever the importer says of it.
    for number in ["010", "0_17", "-010", "+07", "00"] {
        for told in lines(&format!(
            "meta: {{id: t}}\nseq:\n  - {{id: a, size: {number}}}\n"
        )) {
            assert!(!told.contains("is no expression"), "{number}: {told}");
        }
    }
    let keys = "
        0+7 1 => line 4: /enums/e/0+7: an enum names whole numbers, and this is none
        10 010 => fine
        9 -011 => fine
        8 010 => line 5, column 5: the key `010` is already on line 4
        -9 -0_11 => line 5, column 5: the key `-0_11` is already on line 4
        0 00 => line 5, column 5: the key `00` is already on line 4
        ";
    table(keys, |cells| {
        let told = lines(&format!(
            "meta: {{id: t}}\nenums:\n  e:\n    {}: b\n",
            cells[0].replace(' ', ": a\n    ")
        ));
        if told.is_empty() {
            "fine".into()
        } else {
            told.join(" | ")
        }
    });
}

#[test]
fn a_type_is_named_as_an_expression_names_one() {
    let source =
        "meta: {id: t}\nseq: [{id: a, type: '$'}]\ntypes: {u: {seq: [{id: v, type: u1}]}}\n";
    // From the first type, with blanks between the words, or with the mark of
    // a list, which says nothing here. What the importer has to say of one
    // that it does not read is another matter.
    for name in [
        "u", "::u", ":: u", "t :: u", "u[]", "u [ ]", "::u(1)", " u ",
    ] {
        for told in lines(&source.replace('$', name)) {
            assert!(
                !told.contains("is not the name of a type"),
                "{name}: {told}"
            );
        }
    }
    for name in [
        "::", ":::u", "u::", "u::::u", "u v", "U", "u]", "u[", "u[][]", "[]",
    ] {
        let told = format!("line 2: /seq/0/type: `{name}` is not the name of a type");
        assert_eq!(lines(&source.replace('$', name)), [told], "{name}");
    }
}

#[test]
fn a_version_of_the_language_is_one_that_there_is() {
    let rows = "
        0.6 => fine
        0.9 => fine
        '0.10' => fine
        '0.11' => fine
        0.12 => fine
        0.11.2 => fine
        0.6.0 => fine
        '0.12.0' => fine
        0.5 => AT there is no version before 0.6 to want, and this is 0.5
        0.5.99 => AT there is no version before 0.6 to want, and this is 0.5.99
        # YAML reads two numbers with a dot between as one.
        0.10 => AT there is no version before 0.6 to want, and this is 0.1, which `0.10` is without quotes
        0.13 => AT version 0.13 HIGH
        0.12.1 => AT version 0.12.1 HIGH
        1.00 => AT version 1.0 HIGH
        0.99999999999999999999999999 => AT version 0.99999999999999999999999999 HIGH
        1 => AT NONE `1`
        0.7f => AT NONE `0.7f`
        0.07 => AT NONE `0.07`
        0.9. => AT NONE `0.9.`
        .9 => AT NONE `.9`
        0.9.1.2 => AT NONE `0.9.1.2`
        a.b => AT NONE `a.b`
        ";
    let rows = rows.replace("AT ", "line 1: /meta/ks-version: ").replace(
        "HIGH",
        "of the language is wanted, and trame follows it to 0.12",
    );
    tells(
        "meta: {id: t, ks-version: $}\n",
        &rows.replace(
            "NONE",
            "a version, as `0.9` or `0.10.1`, is wanted, and this is",
        ),
    );
}

#[test]
fn types_that_are_defined_elsewhere_are_let_through_where_it_is_said() {
    tells(
        "meta: {id: t$}\nseq: [{id: a, type: elsewhere}]\ninstances: {v: {value: a.anything + 1}, w: {value: nothing}}\n",
        "
        , ks-opaque-types: true => line 3: /instances/w/value: `nothing` is no field, parameter or instance of the type `t`
        , ks-opaque-types: yes => line 3: /instances/w/value: `nothing` is no field, parameter or instance of the type `t`
        , ks-opaque-types: false => line 2: /seq/0/type: no type has the name `elsewhere` | line 3: /instances/w/value: `nothing` is no field, parameter or instance of the type `t`
        , endian: le => line 2: /seq/0/type: no type has the name `elsewhere` | line 3: /instances/w/value: `nothing` is no field, parameter or instance of the type `t`
        ",
    );
}

#[test]
fn what_a_type_shows_is_a_string_and_each_type_has_its_names() {
    tells(
        "{meta: {id: t}, seq: [{id: n, type: u1}], $]}}}}}\n",
        "
        to-string: n.to_s, types: {a: {types: {b: {to-string: m.to_s + _root.n.to_s, seq: [{id: m, type: u1} => fine
        to-string: m.to_s, types: {a: {types: {b: {to-string: m, seq: [{id: m, type: u1}
          => line 1: /to-string: `m` is no field, parameter or instance of the type `t` | line 1: /types/a/types/b/to-string: a string is wanted, and this is a whole number
        to-string: n.to_s, types: {a: {types: {b: {to-string: m +, seq: [{id: m, type: u1}
          => line 1: /types/a/types/b/to-string: `m +` is no expression: unexpected end of expression at offset 3
        ",
    );
}

#[test]
fn an_import_that_is_not_there_has_a_place() {
    let dir = Directory::of(
        "== t.ksy\nmeta: {id: t, imports: [other, nowhere]}\n== other.ksy\nmeta: {id: other}\n== one.ksy\nmeta: {id: t, imports: nowhere}\n",
    );
    // A file that is not there is in no description.
    for (file, asks, place, why) in [
        (
            "t.ksy",
            "t.ksy",
            Some("/meta/imports/1"),
            "import/not found",
        ),
        (
            "one.ksy",
            "one.ksy",
            Some("/meta/imports"),
            "import/not found",
        ),
        ("missing.ksy", "missing.ksy", None, "file/not readable"),
    ] {
        let Err(Refused::Load { error, at }) = check_from(&dir.join(file), &[&dir]) else {
            panic!("{file}")
        };
        assert_eq!((error.file, at.as_deref()), (dir.join(asks), place));
        assert_eq!(error.error.construct, why);
    }
}

#[test]
fn the_faults_of_all_the_files_are_told_each_with_its_own() {
    let first = "meta: {id: t, imports: [far]}\nseq: [{id: a, type: 'far::x', if: b}]\n";
    let broken = "meta: {id: broken, imports: [far]}\nseq: [{id: a, sise: 1}]\n";
    let far = "meta: {id: far}\ntypes: {x: {seq: [{id: a, type: u1, if: 1}]}}\n";
    let dir = Directory::of(&format!(
        "== t.ksy\n{first}== broken.ksy\n{broken}== far.ksy\n{far}"
    ));
    let told = |file: &str| match check_from(&dir.join(file), &[&dir]) {
        Err(Refused::Faults { faults, load }) => {
            let told = faults.iter().map(|one| {
                format!(
                    "{} {} {}",
                    name(&one.file),
                    one.line,
                    one.at.as_deref().unwrap_or_default()
                )
            });
            (told.collect::<Vec<_>>(), load)
        }
        other => panic!("{other:?}"),
    };
    let expected = ["t.ksy 2 /seq/0/if", "far.ksy 2 /types/x/seq/0/if"];
    assert_eq!(told("t.ksy"), (expected.map(String::from).to_vec(), None));
    // The text of a file is wrong: what it means is not looked at, and what
    // the importer says of it is kept.
    let (faults, load) = told("broken.ksy");
    assert_eq!(faults, ["broken.ksy 2 /seq/0/sise"]);
    let load = load.unwrap();
    assert_eq!(load.error.construct, "unknown key/attribute: sise");

    // In one line, for a report that has one for each description.
    let in_one = |file: &str| LoadError::from(check_from(&dir.join(file), &[&dir]).unwrap_err());
    assert_eq!(in_one("broken.ksy"), load);
    let error = in_one("t.ksy");
    assert_eq!(error.file, dir.join("t.ksy"));
    let b = "line 2: description/faults: /seq/0/if: `b` is no field, parameter or instance of the type `t`";
    assert_eq!(
        error.error.to_string(),
        format!("{b}; /types/x/seq/0/if: a boolean is wanted, and this is a whole number")
    );

    // Read alone, what the other file holds is not looked at.
    let alone =
        |source: &str| check_alone(source).map_or_else(|error| error.to_string(), |ty| ty.id);
    assert_eq!(alone(first), b);
    assert_eq!(alone(&first.replace(", if: b", "")), "t");
    assert_eq!(
        alone(broken),
        "line 2: unknown key/attribute: sise: not known"
    );
    assert!(alone("meta: {id: t, ks-version: 9.9}").contains("/meta/ks-version: "));
}

#[test]
fn a_text_with_no_end_to_its_nesting_is_told_and_no_crash() {
    // On the stack that a thread has: the check goes as deep as the tree.
    let run = |source: String| {
        let thread = std::thread::Builder::new().stack_size(2 << 20);
        thread
            .spawn(move || lines(&source))
            .unwrap()
            .join()
            .unwrap()
    };
    let nested = |types: usize| {
        let levels: String = (0..types)
            .map(|depth| format!("{0}types:\n{0} a:\n", "  ".repeat(depth)))
            .collect();
        let [told] = &run(format!("meta: {{id: t}}\n{levels}"))[..] else {
            panic!("{types}")
        };
        told.clone()
    };
    // Each type is two levels of the text. The last is no mapping.
    let deep = nested(20);
    assert!(
        deep.ends_with("/types/a: a mapping is wanted, and nothing is there"),
        "{deep}"
    );
    let deeper = nested(200);
    assert!(deeper.contains("document nested too deeply"), "{deeper}");

    let parens = |count: usize| {
        run(format!(
            "meta: {{id: t}}\ninstances: {{v: {{value: '{}1{}'}}}}\n",
            "(".repeat(count),
            ")".repeat(count)
        ))
    };
    assert_eq!(parens(20), [""; 0]);
    // What is shown of a long text is its start.
    let [told] = &parens(5_000)[..] else {
        panic!("one fault")
    };
    assert!(
        told.starts_with("line 2: /instances/v/value: `((((") && told.len() < 200,
        "{told:?}"
    );
}
