//! The values that the bench `values` times are the same on both sides:
//! those of both engines, and those of the parsers they are timed next to,
//! on the short inputs of the bench.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Cursor;

use img_parts::Bytes;
use saphyr::{LoadableYamlNode, Scalar, Yaml};
use serde_json::Value;
use simd_json::prelude::*;
use trame_cli::{Engine, Item, Kind};
use trame_testing::{drawn::drawn, texts};

#[path = "../benches/batches/mod.rs"]
mod batches;
#[allow(dead_code)]
#[path = "../benches/formats/mod.rs"]
mod formats;
#[allow(dead_code)]
#[path = "../../trame-jit/benches/inputs/mod.rs"]
mod inputs;
use formats::Format;
use trame_testing::tag;

fn format(title: &str) -> Format {
    let mut all = formats::all(true);
    let at = all.iter().position(|format| format.title == title);
    all.swap_remove(at.unwrap_or_else(|| panic!("no format is {title}")))
}

/// Looks at the values of the input of a format, once both engines gave
/// the same.
fn values(format: &Format, look: impl FnOnce(Item)) {
    values_of(format, &format.input, look);
}

fn values_of(format: &Format, input: &[u8], look: impl FnOnce(Item)) {
    let [reference, compiled] = [Engine::Reference, Engine::Compiled].map(|engine| {
        let parser = format.parser(engine);
        let fields = parser.fields(input).unwrap().expect("a match");
        assert_eq!(fields.end, input.len(), "{}", format.title);
        (parser, fields)
    });
    let given = reference.0.values(input, &reference.1).unwrap();
    let same = compiled.0.values(input, &compiled.1).unwrap();
    assert_eq!(given.contents, same.contents, "{}", format.title);
    assert!(given.left_out.is_empty() && given.uncomputed.is_empty());
    look(given.contents.root());
}

/// A value inside others, by the names and the numbers that lead to it.
#[track_caller]
fn at<'c>(from: Item<'c>, path: &str) -> Item<'c> {
    path.split('/').fold(from, |item, step| {
        let inside = match step.parse() {
            Ok(index) => item.nth(index),
            Err(_) => item.get(step),
        };
        inside.unwrap_or_else(|| panic!("no {step} of {path}"))
    })
}

#[track_caller]
fn int(from: Item, path: &str) -> i128 {
    at(from, path).as_int().expect("a whole number")
}

fn like_serde(ours: Item, theirs: &Value) -> bool {
    match (ours.kind(), theirs) {
        (Kind::Null, Value::Null) => true,
        (Kind::Bool(one), Value::Bool(other)) => one == *other,
        (Kind::Int(one), Value::Number(other)) => other.as_i128() == Some(one),
        (Kind::Float(one), Value::Number(other)) => other.is_f64() && other.as_f64() == Some(one),
        (Kind::Str(one), Value::String(other)) => one == other,
        (Kind::List(ours), Value::Array(theirs)) => {
            ours.len() == theirs.len() && ours.zip(theirs).all(|(a, b)| like_serde(a, b))
        }
        (Kind::Map(ours), Value::Object(theirs)) => {
            let like = |(key, value): (Item, Item)| {
                let other = key.as_str().and_then(|key| theirs.get(key));
                other.is_some_and(|other| like_serde(value, other))
            };
            ours.len() == theirs.len() && { ours }.all(like)
        }
        _ => false,
    }
}

fn like_simd(ours: Item, theirs: &simd_json::BorrowedValue) -> bool {
    match ours.kind() {
        Kind::Null => theirs.is_null(),
        Kind::Bool(one) => theirs.as_bool() == Some(one),
        Kind::Int(one) => theirs.as_i128() == Some(one),
        Kind::Float(one) => theirs.as_f64() == Some(one) && theirs.as_i128().is_none(),
        Kind::Str(one) => theirs.as_str() == Some(one),
        Kind::List(ours) => theirs.as_array().is_some_and(|theirs| {
            ours.len() == theirs.len() && ours.zip(theirs).all(|(a, b)| like_simd(a, b))
        }),
        Kind::Map(ours) => theirs.as_object().is_some_and(|theirs| {
            let like = |(key, value): (Item, Item)| {
                let other = key.as_str().and_then(|key| theirs.get(key));
                other.is_some_and(|other| like_simd(value, other))
            };
            ours.len() == theirs.len() && { ours }.all(like)
        }),
        _ => false,
    }
}

#[test]
fn json_is_the_tree_that_the_others_give() {
    for title in ["JSON, compact", "JSON, indented"] {
        let format = format(title);
        let theirs: Value = serde_json::from_slice(&format.input).unwrap();
        let mut copy = format.input.clone();
        let borrowed = simd_json::to_borrowed_value(&mut copy).unwrap();
        values(&format, |ours| {
            assert!(like_serde(ours, &theirs), "{title}, serde_json");
            assert!(like_simd(ours, &borrowed), "{title}, simd-json");
        });
    }
}

fn like_saphyr(ours: Item, theirs: &Yaml) -> bool {
    match (ours.kind(), theirs) {
        (Kind::List(ours), Yaml::Sequence(theirs)) => {
            ours.len() == theirs.len() && ours.zip(theirs).all(|(a, b)| like_saphyr(a, b))
        }
        // In the same order.
        (Kind::Map(ours), Yaml::Mapping(theirs)) => {
            let mut both = ours.zip(theirs.iter());
            let like = |((key, value), (a, b)): ((Item, Item), (&Yaml, &Yaml))| {
                like_saphyr(key, a) && like_saphyr(value, b)
            };
            ours.len() == theirs.len() && both.all(like)
        }
        (one, Yaml::Value(other)) => match (one, other) {
            (Kind::Null, Scalar::Null) => true,
            (Kind::Bool(one), Scalar::Boolean(other)) => one == *other,
            (Kind::Int(one), Scalar::Integer(other)) => one == i128::from(*other),
            (Kind::Float(one), Scalar::FloatingPoint(other)) => one == other.0,
            (Kind::Str(one), Scalar::String(other)) => one == other,
            _ => false,
        },
        _ => false,
    }
}

#[test]
fn yaml_is_the_tree_that_saphyr_gives() {
    let format = format("YAML, block style");
    let text = std::str::from_utf8(&format.input).unwrap();
    let theirs = Yaml::load_from_str(text).unwrap();
    assert_eq!(theirs.len(), 1);
    values(&format, |ours| assert!(like_saphyr(ours, &theirs[0])));
}

#[test]
fn a_png_is_the_chunks_and_the_header_that_the_others_give() {
    let format = format("PNG");
    let shared = Bytes::copy_from_slice(&format.input);
    let parts = img_parts::png::Png::from_bytes(shared).unwrap();
    let decoder = png::Decoder::new(Cursor::new(&format.input[..]));
    let reader = decoder.read_info().unwrap();
    let info = reader.info();
    values(&format, |ours| {
        let chunks = at(ours, "chunks").as_list().unwrap();
        assert_eq!(chunks.len(), parts.chunks().len());
        assert!(chunks.len() >= 3);
        for (chunk, part) in chunks.zip(parts.chunks()) {
            assert_eq!(at(chunk, "kind").as_str().unwrap().as_bytes(), part.kind());
            let bytes = part.contents();
            assert_eq!(int(chunk, "len"), bytes.len() as i128);
            if &part.kind() == b"IHDR" {
                assert_eq!(int(chunk, "body/width"), info.width.into());
                assert_eq!(int(chunk, "body/height"), info.height.into());
                assert_eq!(int(chunk, "body/depth"), info.bit_depth as i128);
                assert_eq!(int(chunk, "body/color"), info.color_type as i128);
                assert_eq!(int(chunk, "body/interlaced"), info.interlaced.into());
            } else {
                assert_eq!(at(chunk, "body").as_bytes(), Some(&bytes[..]));
            }
        }
    });
}

#[test]
fn a_jpeg_is_the_segments_that_img_parts_gives() {
    let format = format("JPEG");
    let shared = Bytes::copy_from_slice(&format.input);
    let parts = img_parts::jpeg::Jpeg::from_bytes(shared).unwrap();
    let (last, others) = parts.segments().split_last().expect("segments");
    values(&format, |ours| {
        let segments = at(ours, "segments").as_list().unwrap();
        assert_eq!(segments.len(), parts.segments().len());
        assert!(!others.is_empty());
        for (segment, part) in segments.zip(parts.segments()) {
            assert_eq!(int(segment, "marker"), part.marker().into());
            assert_eq!(int(segment, "len"), part.contents().len() as i128 + 2);
            match at(segment, "body").as_bytes() {
                Some(bytes) => assert_eq!(bytes, &part.contents()[..]),
                None => {
                    let (width, height) = parts.dimensions().expect("a frame");
                    assert_eq!(int(segment, "body/width"), width.into());
                    assert_eq!(int(segment, "body/height"), height.into());
                    let tables = at(segment, "body/tables").as_bytes().unwrap();
                    assert_eq!(tables, &part.contents()[6..]);
                }
            }
        }
        let scan = at(ours, "scan").as_bytes().unwrap();
        assert!(last.has_entropy());
        assert_eq!(scan.len(), last.len_with_entropy() - last.len());
    });
}

#[test]
fn a_sound_is_the_samples_that_hound_gives() {
    let format = format("WAV");
    let reader = hound::WavReader::new(Cursor::new(&format.input[..])).unwrap();
    let spec = reader.spec();
    let samples: Vec<i16> = reader.into_samples().map(Result::unwrap).collect();
    values(&format, |ours| {
        let about = at(ours, "body/chunks/0/body");
        assert_eq!(int(about, "channels"), spec.channels.into());
        assert_eq!(int(about, "rate"), spec.sample_rate.into());
        assert_eq!(int(about, "bits"), spec.bits_per_sample.into());
        let given = at(ours, "body/chunks/1/body/samples").as_list().unwrap();
        assert_eq!(given.len(), samples.len());
        let mut both = given.zip(&samples);
        assert!(both.all(|(one, other)| one.as_int() == Some((*other).into())));
        // All at once, as the benchmark takes them.
        let given = at(ours, "body/chunks/1/body/samples").as_column().unwrap();
        assert_eq!(given.numbers(), Some(samples));
    });
}

#[test]
fn lines_are_those_of_the_standard_library() {
    let format = format("Lines of ASCII");
    let text = std::str::from_utf8(&format.input).unwrap();
    values(&format, |ours| {
        let ours: Vec<_> = ours.as_list().unwrap().map(Item::as_str).collect();
        let theirs: Vec<_> = text.lines().map(Some).collect();
        assert!(theirs.len() > 50);
        assert_eq!(ours, theirs);
    });
}

#[test]
fn base64_is_the_bytes_that_base64_simd_gives() {
    let format = format("Base64");
    let theirs = base64_simd::STANDARD.decode_to_vec(&format.input).unwrap();
    values(&format, |ours| {
        assert_eq!(at(ours, "data").as_bytes(), Some(&theirs[..]));
    });
}

/// How the structure of YAML and `saphyr` read one text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Alike {
    /// The same tree.
    Same,
    /// No document for either.
    Neither,
    /// A key given twice, which `saphyr` refuses.
    Twice,
    /// Only `saphyr`: what the structure leaves out of YAML.
    LeftOut,
}

#[tag(drawn)]
#[test]
fn yaml_drawn_at_random_is_what_saphyr_gives() {
    let format = format("YAML, block style");
    let parser = format.parser(Engine::Compiled);
    let alike = RefCell::new(BTreeMap::<Alike, usize>::new());
    let one = |input: &[u8]| {
        let text = std::str::from_utf8(input).unwrap();
        let theirs = Yaml::load_from_str(text);
        let fields = parser.fields(input).unwrap();
        let ours = fields.as_ref();
        let ours = ours.map(|fields| parser.values(input, fields).unwrap());
        let found = match (ours, theirs) {
            (Some(ours), Ok(theirs)) => {
                let [theirs] = &theirs[..] else {
                    panic!("{text:?} is {theirs:?}");
                };
                let root = ours.contents.root();
                assert!(like_saphyr(root, theirs), "{text:?}: {theirs:?}");
                Alike::Same
            }
            (Some(_), Err(why)) => {
                assert!(why.info().starts_with("duplicated key"), "{text:?}: {why}");
                Alike::Twice
            }
            (None, Ok(_)) => Alike::LeftOut,
            (None, Err(_)) => Alike::Neither,
        };
        *alike.borrow_mut().entry(found).or_default() += 1;
    };
    texts::YAML.known().iter().for_each(|input| one(input));
    drawn(2000, 120, |c| one(&texts::YAML.near(c)));
    let alike = alike.into_inner();
    let count = |of| alike.get(&of).copied().unwrap_or(0);
    let all = [Alike::Same, Alike::Neither, Alike::Twice, Alike::LeftOut].map(count);
    assert!(
        all[0] > 500 && all[1..].iter().all(|of| *of > 20),
        "{all:?}"
    );
}

/// Each file of a batch of the bench `batch`, and its values.
fn batch(title: &str, look: impl Fn(&[u8], Item)) {
    let all = batches::all(true);
    let batch = all.iter().find(|batch| batch.format.title == title);
    let batch = batch.expect("a batch");
    assert_eq!(batch.files.len(), batches::FILES);
    for file in &batch.files {
        values_of(&batch.format, file, |values| look(file, values));
    }
}

#[test]
fn a_sound_in_frames_is_the_packets_that_symphonia_gives() {
    use symphonia_core::formats::{FormatOptions, FormatReader};
    use symphonia_core::io::MediaSourceStream;
    batch("MP3", |file, values| {
        let source = Box::new(Cursor::new(file.to_vec()));
        let source = MediaSourceStream::new(source, Default::default());
        let options = FormatOptions::default();
        let mut reader = symphonia_bundle_mp3::MpaReader::try_new(source, options).unwrap();
        let frames = at(values, "frames").as_list().unwrap();
        assert!(frames.len() > 1);
        for frame in frames {
            let packet = reader.next_packet().unwrap().expect("as many");
            let body = at(frame, "body").as_bytes().unwrap();
            assert_eq!(packet.data[4..], *body);
            assert_eq!(int(frame, "len"), packet.data.len() as i128);
        }
        assert!(reader.next_packet().unwrap().is_none());
    });
}

#[test]
fn records_are_those_that_apache_avro_gives() {
    use apache_avro::types::Value;
    batch("Avro", |file, values| {
        let mut records = apache_avro::Reader::new(file).unwrap();
        let schema = at(values, "metadata/0/entries/0/value/value").as_bytes();
        assert_eq!(schema, Some(batches::SCHEMA.as_bytes()));
        let mut count = 0;
        for block in at(values, "blocks").as_list().unwrap() {
            for ours in at(block, "records/records").as_list().unwrap() {
                let Value::Record(theirs) = records.next().unwrap().unwrap() else {
                    panic!("no record")
                };
                for (name, theirs) in theirs {
                    let same = match theirs {
                        Value::Long(value) => int(ours, &format!("{name}/value")) == value.into(),
                        Value::Int(value) => int(ours, &format!("{name}/value")) == value.into(),
                        Value::String(value) => {
                            at(ours, "name/value").as_str() == Some(value.as_str())
                        }
                        Value::Double(value) => at(ours, &name).as_float() == Some(value),
                        Value::Boolean(value) => int(ours, &name) == value.into(),
                        other => panic!("{other:?}"),
                    };
                    assert!(same, "{name}");
                }
                count += 1;
            }
        }
        assert!(count >= 100 && records.next().is_none(), "{count}");
    });
}
