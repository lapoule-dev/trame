# What the types of descriptions depend on

- Source: https://github.com/kaitai-io/kaitai_struct_formats
- Revision: `8654656f8d7e1248714618d9c174d7a2d7f4d1c9`
- Descriptions: 194
- Read: 194
- Types: 1700
- References to types: 2236
- References to enums: 1606
- Names that name nothing: 0
- Types that can be read alone: 663
- Of which all they depend on can be too: 322
- Components of more than one type: 31
- Longest chain of components: 12

A type is counted with the description that declares it: with those each
description imports, 2155 types were looked at. A type can be read alone
when its own text uses neither `_parent` nor `_root` (a root is its own
`_root`), it has no parameter, and it inherits no byte order, bit order
or encoding that it uses. Descriptions that import each other find the
same component: it is listed once.

## References

| Made by | Count |
|---|---:|
| Type of a field of the sequence | 1201 |
| Type of an instance | 167 |
| Case of a switch | 827 |
| Type of a parameter | 6 |
| `.as<...>` | 31 |
| `sizeof<...>` or `bitsizeof<...>` | 4 |
| Enum of a field, instance or parameter | 393 |
| `enum::label` | 1213 |

## Components of more than one type

| Description | Size | Types |
|---|---:|---|
| `archive/nix_nar.ksy` | 4 | `nix_nar::node`, `nix_nar::type_directory`, `nix_nar::type_directory::dir_entry`, `nix_nar::type_directory::dir_entry_body` |
| `archive/zip.ksy` | 2 | `zip::central_dir_entry`, `zip::pk_section` |
| `common/riff.ksy` | 2 | `riff::chunk_type`, `riff::list_chunk_data` |
| `executable/dex.ksy` | 4 | `dex::annotation_element`, `dex::encoded_annotation`, `dex::encoded_array`, `dex::encoded_value` |
| `executable/java_class.ksy` | 2 | `java_class::attribute_info`, `java_class::attribute_info::attr_body_code` |
| `executable/mach_o.ksy` | 2 | `mach_o::dyld_info_command::export_node`, `mach_o::dyld_info_command::export_node::child` |
| `executable/mach_o.ksy` | 3 | `mach_o::cs_blob::expr`, `mach_o::cs_blob::expr::and_expr`, `mach_o::cs_blob::expr::or_expr` |
| `executable/mach_o.ksy` | 5 | `mach_o::cs_blob`, `mach_o::cs_blob::blob_index`, `mach_o::cs_blob::requirements`, `mach_o::cs_blob::requirements_blob_index`, `mach_o::cs_blob::super_blob` |
| `executable/python_pyc_27.ksy` | 3 | `python_pyc_27::code_object`, `python_pyc_27::py_object`, `python_pyc_27::py_object::tuple` |
| `filesystem/cramfs.ksy` | 2 | `cramfs::dir_inode`, `cramfs::inode` |
| `filesystem/iso9660.ksy` | 3 | `iso9660::dir_entries`, `iso9660::dir_entry`, `iso9660::dir_entry_body` |
| `filesystem/ubifs.ksy` | 3 | `ubifs::block`, `ubifs::branch`, `ubifs::index_header` |
| `game/heaps_pak.ksy` | 2 | `heaps_pak::header::dir`, `heaps_pak::header::entry` |
| `game/minecraft_nbt.ksy` | 3 | `minecraft_nbt::named_tag`, `minecraft_nbt::tag_compound`, `minecraft_nbt::tag_list` |
| `game/renderware_binary_stream.ksy` | 2 | `renderware_binary_stream`, `renderware_binary_stream::list_with_header` |
| `image/dicom.ksy` | 3 | `dicom::seq_item`, `dicom::t_data_element_explicit`, `dicom::t_data_element_implicit` |
| `image/exif.ksy` | 2 | `exif::exif_body::ifd`, `exif::exif_body::ifd_field` |
| `log/mcap.ksy` | 8 | `mcap::attachment_index`, `mcap::chunk`, `mcap::chunk_index`, `mcap::footer`, `mcap::metadata_index`, `mcap::record`, `mcap::records`, `mcap::summary_offset` |
| `log/systemd_journal.ksy` | 2 | `systemd_journal::data_object`, `systemd_journal::journal_object` |
| `macos/ds_store.ksy` | 2 | `ds_store::block`, `ds_store::block::block_data` |
| `media/avi.ksy` | 3 | `avi::block`, `avi::blocks`, `avi::list_body` |
| `media/quicktime_mov.ksy` | 2 | `quicktime_mov::atom`, `quicktime_mov::atom_list` |
| `ml/gguf.ksy` | 2 | `gguf::gguf_body::gguf_array`, `gguf::gguf_body::gguf_value` |
| `network/dns_packet.ksy` | 3 | `dns_packet::domain_name`, `dns_packet::label`, `dns_packet::pointer_struct` |
| `network/ipv4_packet.ksy` | 4 | `ipv4_packet`, `ipv6_packet`, `protocol_body`, `protocol_body::option_hop_by_hop` |
| `security/openpgp_message.ksy` | 4 | `openpgp_message::embedded_signature`, `openpgp_message::signature_packet`, `openpgp_message::subpacket`, `openpgp_message::subpackets` |
| `serialization/asn1/asn1_der.ksy` | 2 | `asn1_der`, `asn1_der::body_sequence` |
| `serialization/bson.ksy` | 4 | `bson`, `bson::code_with_scope`, `bson::element`, `bson::elements_list` |
| `serialization/msgpack.ksy` | 2 | `msgpack`, `msgpack::map_tuple` |
| `serialization/php_serialized_value.ksy` | 6 | `php_serialized_value`, `php_serialized_value::array_contents`, `php_serialized_value::count_prefixed_mapping`, `php_serialized_value::mapping_entry`, `php_serialized_value::object_contents`, `php_serialized_value::php_3_object_contents` |
| `serialization/ruby_marshal.ksy` | 6 | `ruby_marshal::instance_var`, `ruby_marshal::pair`, `ruby_marshal::record`, `ruby_marshal::ruby_array`, `ruby_marshal::ruby_hash`, `ruby_marshal::ruby_struct` |
