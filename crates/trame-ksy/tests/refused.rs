//! The descriptions that Kaitai's compiler refuses, of its own test suite,
//! are refused here too: where each says its fault is, for what it is, and
//! in our words. The descriptions that mean something are not.
//!
//! The first lines of each file of `formats_err` say what the compiler
//! tells: a file, a place in it, and an error or a warning. The place and
//! whether it refuses are compared with those; the words are ours, and are
//! written below.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use trame_ksy::check::{Fault, Refused, check_alone, check_from};
use trame_ksy::gallery::ksy_files;
use trame_ksy::load::LoadError;

/// A directory of the submodules of Kaitai Struct, when it is there.
fn kaitai(name: &str) -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai");
    let found = root.join(name);
    if !ksy_files(&found).is_ok_and(|files| !files.is_empty()) {
        eprintln!("skipped: no {name} of Kaitai Struct (git submodule update --init)");
        return None;
    }
    Some(found)
}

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

fn told(fault: &Fault) -> Told {
    let place = match &fault.at {
        Some(at) => at.clone(),
        None => format!("{}:{}", fault.line, fault.column),
    };
    (name(&fault.file), place, fault.warning)
}

/// What is told of a description, and the words for it.
fn found(file: &Path, dirs: &[PathBuf]) -> (BTreeSet<Told>, Vec<String>) {
    match check_from(file, dirs) {
        Ok(checked) => {
            let said = checked.warnings.iter().map(|one| one.said.clone());
            (checked.warnings.iter().map(told).collect(), said.collect())
        }
        Err(Refused::Faults { faults, .. }) => {
            assert!(!faults.is_empty(), "{}", file.display());
            assert!(!faults.iter().any(|fault| fault.warning));
            let said = faults.iter().map(|one| one.said.clone());
            (faults.iter().map(told).collect(), said.collect())
        }
        Err(Refused::Load { error, at }) => {
            let place = at.unwrap_or_default();
            let told = BTreeSet::from([(name(&error.file), place, false)]);
            let said = format!("{}: {}", error.error.construct, error.error.msg);
            (told, vec![said])
        }
    }
}

/// Those that are not refused, as the compiler does not refuse them: it
/// warns of the names of their encodings.
const ENCODINGS: [&str; 4] = [
    "encoding_meta_bad",
    "encoding_meta_warnings",
    "encoding_str_bad",
    "encoding_str_warnings",
];
/// It warns of the names of their fields, which its style guide would have
/// say what they count.
const STYLE: [&str; 6] = [
    "style_bad_len_inst_pos",
    "style_bad_len_inst_value",
    "style_bad_len_seq",
    "style_bad_num_inst_pos",
    "style_bad_num_inst_value",
    "style_bad_num_seq",
];
/// Nothing is wrong with them: others import them, and are wrong.
const IMPORTED: [&str; 2] = ["params_def_subtype_imported", "params_def_top_imported"];
/// The suite does not know yet what the compiler should say of it.
const NOT_STATED: &str = "expr_sizeof_value_dynamic3";

/// What is told of each, in our words. `$` stands for the name of the
/// description.
const SAID: [(&str, &[&str]); 156] = [
    (
        "attr_bad_id",
        &["`BAD` is not a name: a small letter, then small letters, digits and `_`"],
    ),
    (
        "attr_bad_if",
        &["a boolean is wanted, and this is a whole number"],
    ),
    (
        "attr_bad_if2",
        &["a boolean is wanted, and this is a whole number"],
    ),
    ("attr_bad_key", &["no such key goes here"]),
    (
        "attr_bad_pad_right_neg",
        &["a number from 0 to 255 is wanted, and this is `-1`"],
    ),
    (
        "attr_bad_pad_right_over_255",
        &["a number from 0 to 255 is wanted, and this is `256`"],
    ),
    (
        "attr_bad_size",
        &["a whole number is wanted, and this is a string"],
    ),
    (
        "attr_bad_size_str",
        &["a whole number is wanted, and this is a string"],
    ),
    (
        "attr_bad_terminator_neg",
        &["a number from 0 to 255 is wanted, and this is `-1`"],
    ),
    (
        "attr_bad_terminator_over_255",
        &["a number from 0 to 255 is wanted, and this is `256`"],
    ),
    (
        "attr_bad_to_string",
        &["a string is wanted, and this is a whole number"],
    ),
    (
        "attr_bad_valid_any_of",
        &["a whole number is not compared with a boolean"],
    ),
    (
        "attr_bad_valid_eq_long",
        &["a whole number is not compared with a string"],
    ),
    (
        "attr_bad_valid_eq_short",
        &["a whole number is not compared with a string"],
    ),
    (
        "attr_bad_valid_expr",
        &["a boolean is wanted, and this is a whole number"],
    ),
    (
        "attr_bad_valid_in_enum_false",
        &["only `true` says something here: leave the key out"],
    ),
    (
        "attr_bad_valid_in_enum_no_enum",
        &["the field has no enum for its value to be in"],
    ),
    (
        "attr_bad_valid_range",
        &[
            "a whole number is not compared with a boolean",
            "a whole number is not compared with a string",
        ],
    ),
    (
        "attr_bad_valid_repeat_eq_short",
        &["a whole number is not compared with a list of whole numbers"],
    ),
    (
        "attr_int_wo_default_endian",
        &["nothing says the byte order of this number"],
    ),
    (
        "attr_invalid_repeat_expr",
        &["a whole number is wanted, and this is a string"],
    ),
    (
        "attr_invalid_repeat_until",
        &["a boolean is wanted, and this is a whole number"],
    ),
    (
        "attr_invalid_switch_eq",
        &["a whole number is not compared with a string"],
    ),
    (
        "attr_invalid_switch_inner",
        &["a whole number is wanted, and this is a boolean"],
    ),
    (
        "encoding_meta_bad",
        &["no encoding is known by the name `foo`"],
    ),
    (
        "encoding_meta_warnings",
        &[
            "the encoding `iso-8859-1` is usually named `ISO-8859-1`",
            "the encoding `uS-ascII` is usually named `ASCII`",
        ],
    ),
    (
        "encoding_str_bad",
        &[
            "no encoding is known by the name `invalid1`",
            "no encoding is known by the name `invalid2`",
        ],
    ),
    (
        "encoding_str_missing",
        &[
            "nothing says the encoding of this string",
            "nothing says the encoding of this string",
            "nothing says the encoding of this string",
        ],
    ),
    (
        "encoding_str_warnings",
        &[
            "the encoding `utF-8` is usually named `UTF-8`",
            "the encoding `latin1` is usually named `ISO-8859-1`",
            "the encoding `iSo-8859-1` is usually named `ISO-8859-1`",
            "the encoding `ISo8859-1` is usually named `ISO-8859-1`",
        ],
    ),
    (
        "enum_bad_type_inst_value",
        &["an enum names whole numbers, and this is a float"],
    ),
    (
        "enum_bad_type_seq_bytes",
        &["an enum names whole numbers, and this is bytes"],
    ),
    (
        "enum_bad_type_seq_usertype",
        &["an enum names whole numbers, and this is a structure of the type `$::dummy`"],
    ),
    (
        "enum_member_name_bad",
        &["`101dogs` is not a name: a small letter, then small letters, digits and `_`"],
    ),
    (
        "enum_member_name_dup",
        &["`cat` is already the name of /enums/animal/1"],
    ),
    (
        "enum_name_bad",
        &["`&aa` is not a name: a small letter, then small letters, digits and `_`"],
    ),
    (
        "enum_unknown_inst_value",
        &["no enum has the name `animal`"],
    ),
    ("enum_unknown_seq", &["no enum has the name `animal`"]),
    (
        "enum_unquoted_null",
        &["a name is wanted, and nothing is there"],
    ),
    (
        "expr_bad_id_inst_value",
        &["`BAD` is not a name: a small letter, then small letters, digits and `_`"],
    ),
    (
        "expr_bad_id_size",
        &["`BAD` is not a name: a small letter, then small letters, digits and `_`"],
    ),
    (
        "expr_bad_not",
        &["`not` takes a boolean, and is given a whole number"],
    ),
    (
        "expr_broken_inst_value",
        &["`1 *` is no expression: unexpected end of expression at offset 3"],
    ),
    (
        "expr_broken_kind_str_unclosed",
        &["`\"hello ` is no expression: unterminated string at offset 0"],
    ),
    (
        "expr_broken_kind_unbalanced",
        &["`(1 + 5` is no expression: expected `)` at offset 6"],
    ),
    (
        "expr_broken_kind_wrong_and",
        &["`foo == 1 && bar == 2` is no expression: unexpected token at offset 10"],
    ),
    (
        "expr_broken_switch_cases",
        &["`^AHEM` is no expression: unexpected token at offset 0"],
    ),
    (
        "expr_broken_switch_on",
        &["`42/` is no expression: unexpected end of expression at offset 3"],
    ),
    (
        "expr_broken_switch_params_call",
        &["`really(`: a parenthesis is not closed"],
    ),
    (
        "expr_broken_valid_eq_long",
        &["`1 *` is no expression: unexpected end of expression at offset 3"],
    ),
    (
        "expr_broken_valid_eq_short",
        &["`1 *` is no expression: unexpected end of expression at offset 3"],
    ),
    (
        "expr_bytes_to_s_arg0",
        &["`to_s` of bytes takes a string, and is given nothing"],
    ),
    (
        "expr_bytes_to_s_arg2",
        &["`to_s` of bytes takes a string, and is given a string, a string"],
    ),
    (
        "expr_bytes_to_s_dynamic_encoding",
        &["`to_s` takes the name of an encoding as it is written, not worked out"],
    ),
    (
        "expr_bytes_to_s_type",
        &["`to_s` of bytes takes a string, and is given a whole number"],
    ),
    ("expr_cast_type_unknown", &["no type has the name `bar`"]),
    (
        "expr_compare_enum",
        &["two values of the enum `animal` are equal or not, and in no order"],
    ),
    (
        "expr_compare_enum2",
        &["a value of the enum `animal` is not compared with a whole number"],
    ),
    (
        "expr_enum_member_unknown",
        &["no value of the enum `animal` has the name `hat`"],
    ),
    (
        "expr_enum_unknown",
        &["no enum has the name `unknown_enum`"],
    ),
    (
        "expr_field_unknown_endian_switch_cases",
        &["`qux` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_endian_switch_on",
        &["`qux` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_if_inst_pos",
        &["`bar` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_if_inst_value",
        &["`bar` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_if_seq",
        &["`bar` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_inst_value_enum",
        &["`bar` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_params_call",
        &["`bar` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_switch_cases",
        &["`ahem` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_switch_on",
        &["`bar` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_switch_params_call",
        &["`bar` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_valid_any_of",
        &[
            "`bar` is no field, parameter or instance of the type `$`",
            "`qux` is no field, parameter or instance of the type `$`",
        ],
    ),
    (
        "expr_field_unknown_valid_eq_long",
        &["`bar` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_valid_eq_short",
        &["`bar` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_valid_expr",
        &["`bar` is no field, parameter or instance of the type `$`"],
    ),
    (
        "expr_field_unknown_valid_range",
        &[
            "`bar` is no field, parameter or instance of the type `$`",
            "`qux` is no field, parameter or instance of the type `$`",
        ],
    ),
    (
        "expr_sizeof_value_dynamic1",
        &["no size is known for the type `$` before a file is read"],
    ),
    (
        "expr_sizeof_value_dynamic2",
        &["no size is known for bytes before a file is read"],
    ),
    (
        "expr_sizeof_value_dynamic3",
        &["no size is known for a list of whole numbers before a file is read"],
    ),
    (
        "expr_unknown_method1",
        &["there is no `frobnicate` of a list of whole numbers"],
    ),
    (
        "expr_unknown_method2",
        &["there is no `frobnicate` of a list of whole numbers"],
    ),
    (
        "id_clash_params_vs_inst_pos",
        &["`foo` is already the name of /params/0/id"],
    ),
    (
        "id_clash_params_vs_inst_value",
        &["`bar` is already the name of /params/1/id"],
    ),
    (
        "id_clash_params_vs_seq",
        &["`foo` is already the name of /params/1/id"],
    ),
    (
        "id_clash_seq_vs_inst_pos",
        &["`foo` is already the name of /seq/0/id"],
    ),
    (
        "id_clash_seq_vs_inst_value",
        &["`bar` is already the name of /seq/1/id"],
    ),
    (
        "id_dup_params",
        &["`foo` is already the name of /params/0/id"],
    ),
    ("id_dup_seq", &["`foo` is already the name of /seq/0/id"]),
    (
        "instance_name_bad",
        &["`_meh` is not a name: a small letter, then small letters, digits and `_`"],
    ),
    (
        "instance_pos_bad",
        &["a whole number is wanted, and this is a string"],
    ),
    (
        "instance_value_null",
        &["an expression is wanted, and nothing is there"],
    ),
    (
        "instance_value_with_size",
        &["a value that is worked out is not read: this does not go with it"],
    ),
    (
        "instance_value_with_type",
        &["a value that is worked out is not read: this does not go with it"],
    ),
    ("io_on_bytes", &["there is no `_io` of bytes"]),
    (
        "many_type_validator",
        &[
            "a boolean is wanted, and this is a whole number",
            "two values of the enum `animal` are equal or not, and in no order",
        ],
    ),
    (
        "meta_bad_bit_endian",
        &["`le` or `be` is wanted, and this is `bad`"],
    ),
    (
        "meta_bad_endian",
        &["`le`, `be` or a switch is wanted, and this is `bad`"],
    ),
    (
        "meta_bad_endian_cases",
        &["`le` or `be` is wanted, and this is `bad`"],
    ),
    (
        "meta_bad_id",
        &["`meta with space` is not a name: a small letter, then small letters, digits and `_`"],
    ),
    (
        "meta_bad_id2",
        &["`_internal` is not a name: a small letter, then small letters, digits and `_`"],
    ),
    (
        "meta_bad_id3",
        &[
            "`all_good_but_ñòńłåƫïȵ` is not a name: a small letter, then small letters, digits and `_`",
        ],
    ),
    ("meta_bad_key", &["no such key goes here"]),
    (
        "meta_bad_ks_version",
        &["a version, as `0.9` or `0.10.1`, is wanted, and this is `0.7f`"],
    ),
    (
        "meta_high_ks_version",
        &["version 99.99.99 of the language is wanted, and trame follows it to 0.12"],
    ),
    (
        "meta_imports_abs_unknown",
        &["import/not found: /unknown_absolute_name"],
    ),
    (
        "meta_imports_null",
        &["a list is wanted, and nothing is there"],
    ),
    (
        "meta_imports_rel2",
        &["import/not found: unknown_relative_name"],
    ),
    (
        "meta_imports_rel_unknown",
        &["import/not found: unknown_relative_name"],
    ),
    (
        "meta_low_ks_version",
        &[
            "there is no version before 0.6 to want, and this is 0.1, which `0.10` is without quotes",
        ],
    ),
    (
        "meta_no_id",
        &["a description names itself, and there is no `id`"],
    ),
    ("meta_not_map", &["a mapping is wanted, and this is `123`"]),
    (
        "nav_parent_multi",
        &["there is no `len_body` of a structure of no known type"],
    ),
    (
        "nav_parent_multi_one_unused",
        &["there is no `len_body` of a structure of no known type"],
    ),
    (
        "nav_parent_unused",
        &["there is no `len_body` of a structure of no known type"],
    ),
    (
        "nav_parent_unused_import",
        &["there is no `len_body` of a structure of no known type"],
    ),
    (
        "params_bad_id",
        &["`BAD` is not a name: a small letter, then small letters, digits and `_`"],
    ),
    (
        "params_call_bad_type_subtype_import",
        &["the parameter `has_trailer` takes a boolean, and is given a float"],
    ),
    (
        "params_call_bad_type_subtype_local",
        &["the parameter `has_trailer` takes a boolean, and is given a float"],
    ),
    (
        "params_call_bad_type_top_import",
        &["the parameter `has_trailer` takes a boolean, and is given a float"],
    ),
    (
        "params_call_bad_type_top_local",
        &["the parameter `has_trailer` takes a boolean, and is given a float"],
    ),
    (
        "params_call_malformed",
        &["the type has 2 parameters, and is given 1"],
    ),
    (
        "params_call_too_many_subtype_import",
        &["the type has 2 parameters, and is given 3"],
    ),
    (
        "params_call_too_many_subtype_local",
        &["the type has 2 parameters, and is given 3"],
    ),
    (
        "params_call_too_many_top_import",
        &["the type has 2 parameters, and is given 3"],
    ),
    (
        "params_call_too_many_top_local",
        &["the type has 2 parameters, and is given 3"],
    ),
    ("params_def_subtype_imported", &[]),
    ("params_def_top_imported", &[]),
    ("params_def_type_unknown", &["no type has the name `bar`"]),
    (
        "repeat_bad",
        &["`expr`, `eos` or `until` is wanted, and this is `bad`"],
    ),
    (
        "repeat_incompatible1",
        &["this goes with `repeat: until` alone"],
    ),
    (
        "repeat_incompatible2",
        &["this goes with `repeat-expr`, and there is none"],
    ),
    (
        "repeat_incompatible3",
        &["this goes with `repeat: expr` alone"],
    ),
    (
        "repeat_wo_expr",
        &["this goes with `repeat-expr`, and there is none"],
    ),
    (
        "repeat_wo_repeat",
        &["this goes with `repeat: until` alone"],
    ),
    (
        "repeat_wo_until",
        &["this goes with `repeat-until`, and there is none"],
    ),
    ("seq_not_array", &["a list is wanted, and this is `foo`"]),
    (
        "style_bad_len_inst_pos",
        &["`size_of_foo` is the size of `foo`, which the name `len_foo` would say"],
    ),
    (
        "style_bad_len_inst_value",
        &["`size_of_foo` is the size of `foo`, which the name `len_foo` would say"],
    ),
    (
        "style_bad_len_seq",
        &["`size_of_foo` is the size of `foo`, which the name `len_foo` would say"],
    ),
    (
        "style_bad_num_inst_pos",
        &["`size_of_foo` is the count of `foos`, which the name `num_foos` would say"],
    ),
    (
        "style_bad_num_inst_value",
        &["`size_of_foo` is the count of `foos`, which the name `num_foos` would say"],
    ),
    (
        "style_bad_num_seq",
        &["`size_of_foo` is the count of `foos`, which the name `num_foos` would say"],
    ),
    (
        "switch_cases_array",
        &["a word for a key is wanted, and this is a list"],
    ),
    (
        "switch_cases_invalid",
        &["a mapping is wanted, and this is `foo`"],
    ),
    (
        "switch_cases_malformed_quoting2",
        &["`AHEM` is not a name: a small letter, then small letters, digits and `_`"],
    ),
    ("switch_invalid_key", &["no such key goes here"]),
    (
        "switch_no_cases",
        &["a switch has `cases`, and there is none"],
    ),
    (
        "switch_no_switch_on",
        &["a switch has `switch-on`, and there is none"],
    ),
    ("top_empty", &["a mapping is wanted, and nothing is there"]),
    ("top_num", &["a mapping is wanted, and this is `1234`"]),
    ("top_str", &["a mapping is wanted, and this is `blah`"]),
    (
        "type_invalid",
        &["the name of a type, or a switch, is wanted, and this is a list"],
    ),
    (
        "type_name_bad",
        &["`2foo` is not a name: a small letter, then small letters, digits and `_`"],
    ),
    (
        "type_unknown",
        &["no type has the name `some_unknown_name`"],
    ),
    (
        "type_unknown_many",
        &[
            "no type has the name `some_unknown_name`",
            "no type has the name `also_unknown_name`",
            "no enum has the name `unknown_enum`",
        ],
    ),
    (
        "type_unknown_switch",
        &["no type has the name `some_unknown_name`"],
    ),
    (
        "yaml_1",
        &["mapping values are not allowed in this context"],
    ),
    ("yaml_dup_keys", &["the key `seq` is already on line 6"]),
];

#[test]
fn each_description_that_kaitai_refuses_is_refused_where_it_says() {
    let Some(refused) = kaitai("tests/formats_err") else {
        return;
    };
    let dirs = [refused.clone()];
    let files = ksy_files(&refused).unwrap();
    let (mut count, mut warned, mut fine) = (0, Vec::new(), Vec::new());
    let (mut wrong, mut words) = (Vec::new(), SAID.iter());
    for file in &files {
        let id = file.file_stem().unwrap().to_str().unwrap().to_string();
        let mut states = stated(&fs::read_to_string(file).unwrap());
        if id == NOT_STATED {
            assert_eq!(states, BTreeSet::new(), "{id}: it is stated now");
            let place = "/instances/body_sizeof/value".to_string();
            states.insert((format!("{id}.ksy"), place, false));
        }
        let (finds, said) = found(file, &dirs);
        if finds != states {
            wrong.push(format!("{id}: {states:?} stated, {finds:?} told: {said:?}"));
        }
        let Some((known, expected)) = words.next() else {
            panic!("{id}: no words for it");
        };
        assert_eq!(id, *known);
        let expected: Vec<String> = expected.iter().map(|one| one.replace('$', &id)).collect();
        if said != expected {
            wrong.push(format!("{id}: {said:?} told, not {expected:?}"));
        }
        match (check_from(file, &dirs), finds.is_empty()) {
            (Err(_), _) => count += 1,
            (Ok(_), false) => warned.push(id),
            (Ok(_), true) => fine.push(id),
        }
    }
    println!(
        "{} descriptions: {count} refused, {} warned of, {} with nothing wrong",
        files.len(),
        warned.len(),
        fine.len()
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!((files.len(), count), (156, 144));
    assert_eq!(warned, [&ENCODINGS[..], &STYLE].concat());
    assert_eq!(fine, IMPORTED);
}

/// How many of the descriptions of a directory are refused, and the words
/// for it.
fn refused_of(root: &Path, dirs: &[PathBuf]) -> (usize, Vec<String>) {
    let mut refused = Vec::new();
    let files = ksy_files(root).unwrap();
    for file in &files {
        if let Err(why) = check_from(file, dirs) {
            refused.push(why.to_string());
        }
    }
    (files.len(), refused)
}

#[test]
fn no_description_that_means_something_is_refused() {
    let none: Vec<String> = Vec::new();
    if let Some(gallery) = kaitai("formats") {
        assert_eq!(
            refused_of(&gallery, &[&gallery].map(Clone::clone)),
            (194, none.clone())
        );
    }
    if let (Some(gallery), Some(suite)) = (kaitai("formats"), kaitai("tests/formats")) {
        let dirs = [suite.join("ks_path"), gallery, suite.clone()];
        assert_eq!(refused_of(&suite, &dirs), (339, none));
    }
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
    let Some(gallery) = kaitai("formats") else {
        return;
    };
    let files = ksy_files(&gallery).unwrap();
    let dirs = [gallery];
    let time = |run: &dyn Fn(&Path)| {
        let once = || {
            let start = Instant::now();
            files.iter().for_each(|file| run(file));
            start.elapsed()
        };
        (0..5).map(|_| once()).min().unwrap_or(Duration::ZERO)
    };
    let read = time(&|file| drop(trame_ksy::load::load_from(file, &dirs)));
    let checked = time(&|file| drop(check_from(file, &dirs)));
    println!(
        "{} descriptions, the least of 5: read in {read:?}, read and checked in {checked:?}",
        files.len()
    );
}

/// A directory of its own for a test, with these files.
fn directory(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trame-refused-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (name, text) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::canonicalize(dir).unwrap()
}

/// What is told of one description, each line with neither the directory
/// nor the name of the file.
fn lines(test: &str, source: &str) -> Vec<String> {
    let dir = directory(test, &[("t.ksy", source)]);
    let file = dir.join("t.ksy");
    let start = format!("{}: ", file.display());
    let told = match check_from(&file, &[&dir]) {
        Ok(checked) => checked.warnings.iter().map(Fault::to_string).collect(),
        Err(refused) => refused.to_string(),
    };
    fs::remove_dir_all(dir).unwrap();
    told.lines()
        .map(|line| line.strip_prefix(&start).unwrap_or(line).to_string())
        .collect()
}

/// A description with these lines under its `meta`.
fn with(rest: &str) -> String {
    format!("meta:\n  id: t\n{rest}")
}

#[test]
fn the_text_is_looked_at_whole_and_each_fault_has_its_line() {
    let source = "\
meta:
  id: t
  endian: [le]
  ks-debug: maybe
  -tool: {any: thing}
foo: 1
params:
  - id: 1st
    type:
    size: 1
seq:
  - blob
  - id: a
    contents: [1, ~, {a: b}]
  - id: b
    type: 'x::Y'
    enum: [1]
    encoding:
  - id: c
    size-eos: maybe
    process: xor(1, 2)
    valid: []
  - id: d
    type: u1
    valid:
      any-of: {a: 1}
      than: 2
  - id: e
    type: x(1, )
    process: Fx(1 +)
  - {id: f, size: 1, process: 'x(1, )'}
instances:
  v:
    value: 1
    if:
    pos: 3
types:
  - x
enums:
  e:
    one: a
    2: {id: b, name: c}
    3: {doc: c}
    4: [d]
";
    let not = "is not a name: a small letter, then small letters, digits and `_`";
    assert_eq!(
        lines("whole", source),
        [
            "line 3: /meta/endian: `le`, `be` or a switch is wanted, and this is a list",
            "line 4: /meta/ks-debug: `true` or `false` is wanted, and this is `maybe`",
            "line 6: /foo: no such key goes here",
            &format!("line 8: /params/0/id: `1st` {not}"),
            "line 9: /params/0/type: the name of a type is wanted, and nothing is there",
            "line 10: /params/0/size: no such key goes here",
            "line 12: /seq/0: a mapping is wanted, and this is `blob`",
            "line 14: /seq/1/contents/1: a byte or a string is wanted, and nothing is there",
            "line 14: /seq/1/contents/2: a byte or a string is wanted, and this is a mapping",
            "line 16: /seq/2/type: `x::Y` is not the name of a type",
            "line 17: /seq/2/enum: the name of an enum is wanted, and this is a list",
            "line 18: /seq/2/encoding: the name of an encoding is wanted, and nothing is there",
            "line 20: /seq/3/size-eos: `true` or `false` is wanted, and this is `maybe`",
            "line 21: /seq/3/process: `xor` takes one value, and is given 2",
            "line 22: /seq/3/valid: an expression, or a mapping, is wanted, and this is a list",
            "line 26: /seq/4/valid/any-of: a list is wanted, and this is a mapping",
            "line 27: /seq/4/valid/than: no such key goes here",
            "line 30: /seq/5/process: `1 +` is no list of values: unexpected token at offset 3",
            "line 31: /seq/6/process: `1, `: nothing is after the last comma",
            "line 35: /instances/v/if: an expression is wanted, and nothing is there",
            "line 36: /instances/v/pos: a value that is worked out is not read: \
             this does not go with it",
            "line 37: /types: a mapping is wanted, and this is a list",
            "line 41: /enums/e/one: an enum names whole numbers, and this is none",
            "line 42: /enums/e/2/name: no such key goes here",
            "line 43: /enums/e/3: a value of an enum has a name, and there is no `id`",
            "line 44: /enums/e/4: a name is wanted, and this is a list",
        ]
    );
}

#[test]
fn what_the_keys_of_a_field_say_together_is_looked_at() {
    let field = |keys: &str| {
        let keys = keys.replace(", ", "\n    ");
        lines("field", &with(&format!("seq:\n  - id: a\n    {keys}\n")))
    };
    let none: Vec<String> = Vec::new();
    for keys in [
        "size: 1",
        "size-eos: true",
        "terminator: 0",
        "contents: ab",
        "type: str, size: 1, encoding: ASCII",
        "type: strz, encoding: ASCII",
        "size: 1, size-eos: false",
        "type: u1, repeat: eos",
        "type: u1, repeat: expr, repeat-expr: 2",
        "type: u1, repeat: until, repeat-until: _ == 0",
    ] {
        assert_eq!(field(keys), none, "{keys}");
    }
    let long = |what: &str| {
        let keys = "`size`, `size-eos` or `terminator`";
        format!("line 4: /seq/0: nothing says how long {what} may be: {keys}")
    };
    assert_eq!(field("doc: x"), [long("these bytes")]);
    assert_eq!(field("size-eos: false"), [long("these bytes")]);
    assert_eq!(field("type: str, encoding: ASCII"), [long("this string")]);
    // Nothing more is told of a field that has a fault already.
    assert_eq!(
        field("foo: x"),
        ["line 5: /seq/0/foo: no such key goes here"]
    );
    let both = "`size` and `size-eos` both say where";
    assert_eq!(
        field("size: 1, size-eos: true"),
        [format!("line 4: /seq/0: {both} these bytes end")]
    );
    assert_eq!(
        field("type: str, size: 1, size-eos: true, encoding: ASCII"),
        [format!("line 4: /seq/0: {both} this string ends")]
    );
    let alone = "this goes with `repeat: until` alone";
    assert_eq!(
        field("type: u1, repeat: eos, repeat-until: 'true'"),
        [format!("line 7: /seq/0/repeat-until: {alone}")]
    );
    // Something that is only said when it is.
    let in_enum = |said: &str| {
        let keys =
            format!("seq:\n  - id: a\n    type: u1\n    enum: e\n    valid: {{in-enum: {said}}}\n");
        lines("field", &with(&format!("{keys}enums: {{e: {{1: one}}}}\n")))
    };
    assert_eq!(in_enum("true"), none);
    for no in ["false", "no", "Off"] {
        let told = "only `true` says something here: leave the key out";
        assert_eq!(
            in_enum(no),
            [format!("line 7: /seq/0/valid/in-enum: {told}")],
            "{no}"
        );
    }
}

#[test]
fn a_number_that_starts_with_a_zero_is_the_one_that_yaml_reads() {
    let none: Vec<String> = Vec::new();
    // What the importer has to say of one that it does not read is another
    // matter: it is an expression for whoever reads the text.
    for number in ["010", "0_17", "-010", "+07", "00"] {
        for told in lines(
            "octal",
            &with(&format!("seq:\n  - {{id: a, size: {number}}}\n")),
        ) {
            assert!(!told.contains("is no expression"), "{number}: {told}");
        }
    }
    let sum = lines("octal", &with("enums:\n  e:\n    0+7: a\n"));
    let none_of_it = "an enum names whole numbers, and this is none";
    assert_eq!(sum, [format!("line 5: /enums/e/0+7: {none_of_it}")]);
    let keys = |one: &str, other: &str| {
        lines(
            "octal",
            &with(&format!("enums:\n  e:\n    {one}: a\n    {other}: b\n")),
        )
    };
    assert_eq!(keys("10", "010"), none);
    assert_eq!(keys("9", "-011"), none);
    for (one, other) in [("8", "010"), ("-9", "-0_11"), ("0", "00")] {
        let told = format!("line 6, column 5: the key `{other}` is already on line 5");
        assert_eq!(keys(one, other), [told], "{other}");
    }
}

#[test]
fn a_type_is_named_as_an_expression_names_one() {
    let named = |name: &str| {
        let types = "types: {u: {seq: [{id: v, type: u1}]}}";
        lines(
            "named",
            &with(&format!("seq:\n  - id: a\n    type: '{name}'\n{types}\n")),
        )
    };
    // From the first type, with blanks between the words, or with the mark
    // of a list, which says nothing here. What the importer has to say of
    // one that it does not read is another matter.
    for name in [
        "u", "::u", ":: u", "t :: u", "u[]", "u [ ]", "::u(1)", " u ",
    ] {
        for told in named(name) {
            assert!(
                !told.contains("is not the name of a type"),
                "{name}: {told}"
            );
        }
    }
    for name in [
        "::", ":::u", "u::", "u::::u", "u v", "U", "u]", "u[", "u[][]", "[]",
    ] {
        let told = format!("line 5: /seq/0/type: `{name}` is not the name of a type");
        assert_eq!(named(name), [told], "{name}");
    }
}

#[test]
fn a_version_of_the_language_is_one_that_there_is() {
    let version = |written: &str| {
        let mut told = lines(
            "version",
            &format!("meta:\n  id: t\n  ks-version: {written}\n"),
        );
        let start = "line 3: /meta/ks-version: ";
        assert!(told.len() < 2, "{told:?}");
        let said = told.pop().unwrap_or_default();
        said.strip_prefix(start).unwrap_or(&said).to_string()
    };
    for fine in [
        "0.6", "0.9", "'0.10'", "'0.11'", "0.12", "0.11.2", "0.6.0", "'0.12.0'",
    ] {
        assert_eq!(version(fine), "", "{fine}");
    }
    let low = |read: &str| format!("there is no version before 0.6 to want, and this is {read}");
    assert_eq!(version("0.5"), low("0.5"));
    assert_eq!(version("0.5.99"), low("0.5.99"));
    // YAML reads two numbers with a dot between as one.
    assert_eq!(version("0.10"), low("0.1, which `0.10` is without quotes"));
    let high = |read: &str| {
        format!("version {read} of the language is wanted, and trame follows it to 0.12")
    };
    assert_eq!(version("0.13"), high("0.13"));
    assert_eq!(version("0.12.1"), high("0.12.1"));
    assert_eq!(version("1.00"), high("1.0"));
    let huge = "0.99999999999999999999999999";
    assert_eq!(version(huge), high(huge));
    for not in ["1", "0.7f", "0.07", "0.9.", ".9", "0.9.1.2", "a.b"] {
        let wanted = "a version, as `0.9` or `0.10.1`, is wanted, and this is";
        assert_eq!(version(not), format!("{wanted} `{not}`"));
    }
}

#[test]
fn a_key_is_written_once() {
    let source = "\
meta: {id: t}
enums:
  e:
    1: a
    0x1: b
    '1': c
-tool:
  - a: 1
    b: 1
    a: 2
";
    assert_eq!(
        lines("twice", source),
        [
            "line 5, column 5: the key `0x1` is already on line 4",
            "line 10, column 5: the key `a` is already on line 8",
        ]
    );
}

#[test]
fn what_the_importer_alone_refuses_is_said_by_it() {
    // Kaitai takes these, or may: nothing is told of the place but the line.
    let one = |source: &str| lines("importer", source);
    let any = with("seq:\n  - id: a\n    type: u1\n    valid: {any-of: 1}\n");
    assert_eq!(one(&any), ["line 6: valid/any-of: a sequence is expected"]);
}

#[test]
fn the_words_of_yaml_for_true_and_an_import_alone_are_taken() {
    let none: Vec<String> = Vec::new();
    let yes = with("seq:\n  - id: a\n    size-eos: yes\n");
    assert_eq!(lines("yes", &yes), none);
    let opaque = "meta:\n  id: t\n  ks-opaque-types: yes\nseq:\n  - {id: a, type: elsewhere}\n";
    assert_eq!(lines("yes", opaque), none);
    let import = "meta:\n  id: t\n  imports: nowhere\n";
    let dir = directory("import-alone", &[("t.ksy", import)]);
    let Err(Refused::Load { at, .. }) = check_from(&dir.join("t.ksy"), &[&dir]) else {
        panic!("not found");
    };
    assert_eq!(at.as_deref(), Some("/meta/imports"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_import_that_is_not_there_has_a_place() {
    let import = "meta:\n  id: t\n  imports:\n    - other\n    - nowhere\n";
    let other = "meta:\n  id: other\n";
    let dir = directory("imports", &[("t.ksy", import), ("other.ksy", other)]);
    let Err(Refused::Load { error, at }) = check_from(&dir.join("t.ksy"), &[&dir]) else {
        panic!("not found");
    };
    assert_eq!(at.as_deref(), Some("/meta/imports/1"));
    assert_eq!(error.error.construct, "import/not found");
    // A file that is not there is in no description.
    let missing = dir.join("missing.ksy");
    let Err(Refused::Load { error, at }) = check_from(&missing, &[&dir]) else {
        panic!("read");
    };
    assert_eq!((error.file, at), (missing, None));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_faults_of_all_the_files_are_told_each_with_its_own() {
    let user = |id: &str, rest: &str| format!("meta:\n  id: {id}\n  imports: [far]\n{rest}");
    let far =
        with("types:\n  x:\n    seq:\n      - {id: a, type: u1, if: 1}\n").replace(": t", ": far");
    let first = user("t", "seq:\n  - {id: a, type: 'far::x', if: b}\n");
    let broken = user("broken", "seq:\n  - {id: a, sise: 1}\n");
    let files = [
        ("t.ksy", first.as_str()),
        ("far.ksy", far.as_str()),
        ("broken.ksy", broken.as_str()),
    ];
    let dir = directory("files", &files);
    let told = |file: &str| match check_from(&dir.join(file), &[&dir]) {
        Err(Refused::Faults { faults, load }) => {
            let told = faults.iter().map(|one| {
                let at = one.at.as_deref().unwrap_or_default();
                format!("{} {} {at}", name(&one.file), one.line)
            });
            (told.collect::<Vec<_>>(), load)
        }
        other => panic!("{other:?}"),
    };
    let expected = ["t.ksy 5 /seq/0/if", "far.ksy 6 /types/x/seq/0/if"];
    assert_eq!(told("t.ksy"), (expected.map(String::from).to_vec(), None));
    // The text of a file is wrong: what it means is not looked at, and what
    // the importer says of it is kept.
    let (faults, load) = told("broken.ksy");
    assert_eq!(faults, ["broken.ksy 5 /seq/0/sise"]);
    let load = load.unwrap();
    assert_eq!(load.error.construct, "unknown key/attribute: sise");

    // In one line, for a report that has one for each description.
    let in_one = |file: &str| LoadError::from(check_from(&dir.join(file), &[&dir]).unwrap_err());
    assert_eq!(in_one("broken.ksy"), load);
    let error = in_one("t.ksy");
    assert_eq!(error.file, dir.join("t.ksy"));
    assert_eq!(
        error.error.to_string(),
        "line 5: description/faults: \
         /seq/0/if: `b` is no field, parameter or instance of the type `t`; \
         /types/x/seq/0/if: a boolean is wanted, and this is a whole number"
    );

    // Read alone, what the other file holds is not looked at.
    let alone = |source: &str| {
        check_alone(source)
            .map(|ty| ty.id)
            .map_err(|e| e.to_string())
    };
    let b = "/seq/0/if: `b` is no field, parameter or instance of the type `t`";
    assert_eq!(
        alone(&first),
        Err(format!("line 5: description/faults: {b}"))
    );
    assert_eq!(alone(&first.replace(", if: b", "")), Ok("t".into()));
    let sise = "line 5: unknown key/attribute: sise: not known";
    assert_eq!(alone(&broken), Err(sise.into()));
    let version = "meta: {id: t, ks-version: 9.9}";
    assert!(alone(version).unwrap_err().contains("/meta/ks-version: "));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn types_that_are_defined_elsewhere_are_let_through_where_it_is_said() {
    let uses = |meta: &str| {
        let source = format!(
            "meta:\n  id: t\n{meta}seq:\n  - {{id: a, type: elsewhere}}\n\
             instances:\n  v: {{value: a.anything + 1}}\n  w: {{value: nothing}}\n"
        );
        lines("opaque", &source)
    };
    let nothing =
        "/instances/w/value: `nothing` is no field, parameter or instance of the type `t`";
    let elsewhere = "/seq/0/type: no type has the name `elsewhere`";
    assert_eq!(
        uses("  ks-opaque-types: true\n"),
        [format!("line 8: {nothing}")]
    );
    let told = [format!("line 5: {elsewhere}"), format!("line 8: {nothing}")];
    assert_eq!(uses("  ks-opaque-types: false\n"), told);
    let told = [format!("line 4: {elsewhere}"), format!("line 7: {nothing}")];
    assert_eq!(uses(""), told);
}

#[test]
fn what_a_type_shows_is_a_string_and_each_type_has_its_names() {
    let source = |top: &str, inner: &str| {
        with(&format!(
            "to-string: {top}\nseq:\n  - {{id: n, type: u1}}\ntypes:\n  a:\n    types:\n      \
             b:\n        to-string: {inner}\n        seq:\n          - {{id: m, type: u1}}\n"
        ))
    };
    let told = |top: &str, inner: &str| lines("shown", &source(top, inner));
    assert_eq!(
        told("n.to_s", "m.to_s + _root.n.to_s"),
        Vec::<String>::new()
    );
    let at = "/types/a/types/b/to-string";
    assert_eq!(
        told("m.to_s", "m"),
        [
            "line 3: /to-string: `m` is no field, parameter or instance of the type `t`".into(),
            format!("line 10: {at}: a string is wanted, and this is a whole number"),
        ]
    );
    let broken = "`m +` is no expression: unexpected end of expression at offset 3";
    assert_eq!(told("n.to_s", "m +"), [format!("line 10: {at}: {broken}")]);
}

#[test]
fn a_text_with_no_end_to_its_nesting_is_told_and_no_crash() {
    // On the stack that a thread has: the check goes as deep as the tree.
    let run = |source: String| {
        let thread = std::thread::Builder::new().stack_size(2 << 20);
        let run = move || lines("nesting", &source);
        thread.spawn(run).unwrap().join().unwrap()
    };
    let nested = |types: usize| {
        let mut source = String::from("meta: {id: t}\n");
        for depth in 0..types {
            let at = "  ".repeat(depth);
            source += &format!("{at}types:\n{at} a:\n");
        }
        source
    };
    // Each type is two levels of the text. The last is no mapping.
    let deep = run(nested(20));
    assert_eq!(deep.len(), 1, "{deep:?}");
    assert!(deep[0].ends_with("/types/a: a mapping is wanted, and nothing is there"));
    let deeper = run(nested(200));
    assert_eq!(deeper.len(), 1, "{deeper:?}");
    assert!(
        deeper[0].contains("document nested too deeply"),
        "{deeper:?}"
    );

    let value = |value: &str| run(with(&format!("instances:\n  v:\n    value: '{value}'\n")));
    let parens = |count: usize| format!("{}1{}", "(".repeat(count), ")".repeat(count));
    assert_eq!(value(&parens(20)), Vec::<String>::new());
    let told = value(&parens(5_000));
    assert_eq!(told.len(), 1);
    assert!(
        told[0].starts_with("line 5: /instances/v/value: `(((("),
        "{told:?}"
    );
    // What is shown of a long text is its start.
    assert!(told[0].len() < 200, "{told:?}");
}
