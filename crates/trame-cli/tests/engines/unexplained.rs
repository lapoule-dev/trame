//! Bytes that a description says nothing explains: read as bytes, told
//! beside the data, and written back, by every engine.

use trame_cli::{Engine, Parser, Put};
use trame_testing::command::{directory, run, run_bytes};
use trame_testing::engines::parser;
use trame_testing::tables::{bytes, table};

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

/// The data of a file, then what is told that nothing explains. What is
/// written with its values is the file.
fn told(parser: &Parser, input: &[u8]) -> String {
    let Some(data) = parser.data(input).unwrap() else {
        return "no match".into();
    };
    let fields = parser.fields(input).unwrap().unwrap();
    assert_eq!(data.unexplained, parser.unexplained(&fields));
    let values = parser.values(input, &fields).unwrap();
    let made = parser.make(&Put::from(values.contents.root())).unwrap();
    assert_eq!(made.bytes, input);
    let told = data.unexplained.iter().map(|one| format!(" ({one})"));
    data.json + &told.collect::<String>()
}

#[test]
fn what_nothing_explains_is_in_the_data_and_is_told() {
    let lines = "
        seq: [{id: a, size: 2, -opaque: true}] => 0102 => {'a':'0102'} (a: 2 bytes)
        seq: [{id: a, size: 2, -opaque: false}] => 0102 => {'a':'0102'}
        seq: [{id: a, size: 2, -opaque: true}] => 01 => no match
        # With no name, what stands for it is told.
        seq: [{type: u1}, {size-eos: true, -opaque: true}] => 0102 => {'_unnamed0':1,'_unnamed1':'02'} (_unnamed1: 1 byte)
        # Of no byte, there is nothing to tell.
        seq: [{id: a, size-eos: true, -opaque: true}] => => {'a':''}
        seq: [{id: a, terminator: 0, -opaque: true}, {id: b, type: u1}] => 01020003 => {'a':'0102','b':3} (a: 2 bytes)
        # Each element, wherever it stands.
        seq: [{id: a, size: 2, -opaque: true, repeat: eos}] => 01020304 => {'a':['0102','0304']} (a/0: 2 bytes) (a/1: 2 bytes)
        seq: [{id: r, type: r, repeat: eos}], types: {r: {seq: [{id: n, type: u1}, {id: x, size: n, -opaque: true}]}} => 01050002aabb => {'r':[{'n':1,'x':'05'},{'n':0,'x':''},{'n':2,'x':'aabb'}]} (r/0/x: 1 byte) (r/2/x: 2 bytes)
        seq: [{id: a, size: 1, -opaque: true, if: true}, {id: b, size: 1, -opaque: true, if: false}] => 01 => {'a':'01'} (a: 1 byte)
        # An expression names them as any bytes.
        seq: [{id: a, size: 2, -opaque: true}, {id: b, size: 'a[0] + a.size'}] => 0102030405 => {'a':'0102','b':'030405'} (a: 2 bytes)
        seq: [{id: a, size: 2, -opaque: true, valid: {eq: '[1, 2]'}}] => 0102 => {'a':'0102'} (a: 2 bytes)
        seq: [{id: a, size: 2, -opaque: true, valid: {eq: '[1, 2]'}}] => 0103 => no match
        seq: [{id: a, size: 2, -opaque: true}], instances: {b: {value: a.last}, c: {value: a}} => 0102 => {'a':'0102','b':2,'c':'0102'} (a: 2 bytes)
        seq: [{id: a, type: u1}], instances: {b: {pos: 1, size: 2, -opaque: true}} => 010203 => {'a':1,'b':'0203'} (b: 2 bytes)
        ";
    table(lines, |cells| {
        let [part, input] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let source = format!("{{meta: {{id: t, endian: be}}, {part}}}");
        let [first, others @ ..] =
            Engine::ALL.map(|engine| told(&parser(&source, engine), &bytes(input)));
        assert!(others.iter().all(|other| *other == first), "{others:?}");
        first.replace('"', "'")
    });
}

/// `parse` and `check` say it once for a file, however many fields there
/// are, and `--each` of each element. It is no fault of the file.
#[test]
fn the_command_says_what_nothing_explains() {
    let source = "{meta: {id: t}, seq: [{id: r, type: r, repeat: eos}], \
        types: {r: {seq: [{id: n, type: u1}, {id: x, size: n, -opaque: true}]}}}";
    let files: [(&str, &[u8]); 4] = [
        ("t.ksy", source.as_bytes()),
        ("one", &[0, 1, 5]),
        ("two", &[2, 5, 6, 1, 7]),
        ("none", &[0]),
    ];
    let dir = directory("unexplained", &files);
    let all = ["one", "two", "none"];
    let expected = "trame: one: nothing explains r/1/x: 1 byte\n\
        trame: two: nothing explains 3 bytes, in 2 fields, the first r/0/x: 2 bytes\n";
    for engine in ["tiered", "compiled", "reference"] {
        for (command, out) in [
            (
                "parse",
                "{\"r\":[{\"n\":0,\"x\":\"\"},{\"n\":1,\"x\":\"05\"}]}\n\
                 {\"r\":[{\"n\":2,\"x\":\"0506\"},{\"n\":1,\"x\":\"07\"}]}\n\
                 {\"r\":[{\"n\":0,\"x\":\"\"}]}\n",
            ),
            (
                "check",
                "one: ok, 3 of 3 bytes\ntwo: ok, 5 of 5 bytes\nnone: ok, 1 of 1 bytes\n",
            ),
        ] {
            let args = [&[command, "--engine", engine, "t.ksy"], &all[..]].concat();
            let ran = run(TRAME, &dir, &args);
            assert_eq!(ran, (Some(0), out.into(), expected.into()), "{engine}");
        }
        let args = ["parse", "--engine", engine, "--each", "r", "t.ksy", "two"];
        let (code, _, told) = run(TRAME, &dir, &args);
        let expected = "trame: two: nothing explains r/0/x: 2 bytes\n\
            trame: two: nothing explains r/1/x: 1 byte\n";
        assert_eq!((code, told), (Some(0), expected.into()), "{engine}");
        // It is written as other bytes are, and may be another one.
        let set = ["--set", "r[0].x=0909", "t.ksy", "two"];
        let args = [&["write", "--engine", engine], &set[..]].concat();
        let (code, written, _) = run_bytes(TRAME, &dir, &args);
        assert_eq!((code, written), (Some(0), vec![2, 9, 9, 1, 7]), "{engine}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
