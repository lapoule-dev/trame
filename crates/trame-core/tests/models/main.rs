//! Structures written with the types of the model: checked, stored, lowered.

#[path = "../by_hand/mod.rs"]
mod by_hand;
mod check;
mod check_bound;
#[path = "../composite_json/mod.rs"]
mod composite_json;
mod composite_types;
mod deps;
mod enrich;
mod found;
mod functions_handed;
mod gaps_check;
mod gaps_explain;
mod gaps_model;
mod gaps_stored;
mod gaps_type_args;
mod known;
mod lower_composites;
mod lower_composites_unsigned;
mod lower_nav_model;
mod lower_process;
mod lower_text;
mod syntax_values;
#[path = "../text_inputs/mod.rs"]
mod text_inputs;
mod tree_index;
mod types_of_values;
mod values_of_a_file;
