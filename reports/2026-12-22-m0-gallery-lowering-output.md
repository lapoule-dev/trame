# Descriptions lowered to plans

- Source: https://github.com/kaitai-io/kaitai_struct_formats
- Revision: `8654656f8d7e1248714618d9c174d7a2d7f4d1c9`
- Descriptions read: 194
- Lowered: 71 (36.6 %)
- Lowered with nothing left unread: 30 (15.5 %)
- Refused: 123
- Not read: 0

## What stands in the way

"Alone" counts the descriptions that nothing else stops.

| Construct | Descriptions | Places | Alone |
|---|---:|---:|---:|
| `expr/field of a structure` | 77 | 247 | 26 |
| `type/bit field` | 62 | 534 | 15 |
| `expr/a bit field as a value` | 14 | 25 | 0 |
| `expr/element of an array` | 14 | 27 | 1 |
| `expr/instance read at a position` | 12 | 18 | 2 |
| `switch/case that is not an integer` | 11 | 11 | 0 |
| `expr/a string as a value` | 9 | 33 | 1 |
| `valid/on a bit field` | 8 | 37 | 0 |
| `valid/on bytes` | 7 | 11 | 0 |
| `expr/string` | 6 | 22 | 0 |
| `expr/method: _sizeof` | 5 | 6 | 2 |
| `expr/array` | 4 | 7 | 0 |
| `expr/bytes as a value` | 4 | 5 | 0 |
| `valid/on a string` | 4 | 4 | 1 |
| `expr/array: last` | 3 | 5 | 0 |
| `expr/bytes: _sizeof` | 3 | 3 | 0 |
| `process/zlib` | 3 | 7 | 0 |
| `valid/on a structure` | 3 | 27 | 0 |
| `expr/cast` | 2 | 4 | 0 |
| `expr/division by other than a power of two` | 2 | 2 | 0 |
| `expr/remainder by other than a power of two` | 2 | 3 | 0 |
| `expr/a float as a value` | 1 | 1 | 1 |
| `expr/array: size` | 1 | 1 | 0 |
| `expr/member of a parameter` | 1 | 1 | 0 |
| `expr/method: substring` | 1 | 2 | 0 |
| `expr/method: to_s` | 1 | 1 | 0 |
| `expr/method: value` | 1 | 1 | 0 |
| `switch/case that is not a constant` | 1 | 1 | 0 |

## Descriptions

| Description | Rules | Fields | Instances unread | In the way |
|---|---:|---:|---:|---|
| `3d/gltf_binary.ksy` | 5 | 10 | 0 | |
| `archive/android_bootldr_asus.ksy` | | | | `valid/on a string` |
| `archive/android_bootldr_huawei.ksy` | | | | `expr/field of a structure` |
| `archive/android_bootldr_qcom.ksy` | 2 | 7 | 1 | |
| `archive/android_dto.ksy` | | | | `expr/field of a structure` |
| `archive/android_img.ksy` | | | | `expr/field of a structure`, `expr/instance read at a position`, `expr/remainder by other than a power of two`, `type/bit field`, `valid/on bytes` |
| `archive/android_sparse.ksy` | | | | `expr/field of a structure` |
| `archive/cpio_old_le.ksy` | | | | `expr/array`, `expr/bytes as a value`, `expr/field of a structure` |
| `archive/gzip.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `archive/lzh.ksy` | | | | `expr/field of a structure`, `type/bit field`, `valid/on a bit field` |
| `archive/mozilla_mar.ksy` | | | | `expr/method: _sizeof` |
| `archive/nix_nar.ksy` | | | | `expr/field of a structure`, `expr/string`, `switch/case that is not an integer`, `valid/on a structure`, `valid/on bytes` |
| `archive/phar_without_stub.ksy` | | | | `expr/element of an array`, `expr/field of a structure`, `type/bit field` |
| `archive/rar.ksy` | | | | `expr/field of a structure`, `type/bit field`, `valid/on a bit field` |
| `archive/respack.ksy` | | | | `expr/field of a structure` |
| `archive/rpm.ksy` | | | | `expr/element of an array`, `expr/field of a structure` |
| `archive/xar.ksy` | | | | `expr/field of a structure`, `process/zlib`, `valid/on a string` |
| `archive/zchunk.ksy` | | | | `expr/element of an array`, `expr/field of a structure`, `type/bit field`, `valid/on a bit field`, `valid/on a structure`, `valid/on bytes` |
| `archive/zip.ksy` | | | | `expr/field of a structure`, `type/bit field`, `valid/on a bit field` |
| `archive/zisofs.ksy` | | | | `expr/field of a structure` |
| `cad/monomakh_sapr_chg.ksy` | 2 | 5 | 0 | |
| `common/bcd.ksy` | | | | `type/bit field` |
| `common/bytes_with_io.ksy` | 1 | 1 | 0 | |
| `common/dos_datetime.ksy` | | | | `type/bit field`, `valid/on a bit field` |
| `common/riff.ksy` | 3 | 5 | 2 | |
| `common/utf16_with_bom.ksy` | | | | `expr/array`, `expr/bytes as a value`, `valid/on bytes` |
| `common/utf8_string.ksy` | | | | `expr/instance read at a position` |
| `common/vlq_base128_be.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `common/vlq_base128_le.ksy` | | | | `expr/element of an array`, `expr/field of a structure`, `type/bit field`, `valid/on a bit field` |
| `database/dbf.ksy` | | | | `expr/bytes: _sizeof`, `expr/element of an array`, `expr/field of a structure` |
| `database/gettext_mo.ksy` | | | | `expr/bytes as a value`, `switch/case that is not a constant` |
| `database/sqlite3.ksy` | 3 | 32 | 1 | |
| `database/tsm.ksy` | 2 | 3 | 1 | |
| `executable/android_nanoapp_header.ksy` | 1 | 9 | 0 | |
| `executable/dex.ksy` | 2 | 25 | 9 | |
| `executable/dos_mz.ksy` | | | | `expr/field of a structure`, `valid/on a string` |
| `executable/elf.ksy` | 2 | 21 | 3 | |
| `executable/java_class.ksy` | | | | `expr/element of an array`, `expr/method: value`, `switch/case that is not an integer`, `valid/on bytes` |
| `executable/mach_o.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `executable/mach_o_fat.ksy` | 2 | 8 | 1 | |
| `executable/microsoft_pe.ksy` | 2 | 4 | 1 | |
| `executable/python_pyc_27.ksy` | 13 | 33 | 0 | |
| `executable/swf.ksy` | | | | `expr/field of a structure`, `process/zlib`, `type/bit field` |
| `executable/uefi_te.ksy` | | | | `expr/field of a structure` |
| `filesystem/amlogic_emmc_partitions.ksy` | | | | `type/bit field` |
| `filesystem/android_super.ksy` | 1 | 0 | 1 | |
| `filesystem/apm_partition_table.ksy` | 1 | 0 | 2 | |
| `filesystem/apple_single_double.ksy` | 2 | 8 | 1 | |
| `filesystem/btrfs_stream.ksy` | 8 | 16 | 0 | |
| `filesystem/cramfs.ksy` | 4 | 18 | 3 | |
| `filesystem/ext2.ksy` | 1 | 0 | 1 | |
| `filesystem/gpt_partition_table.ksy` | 1 | 0 | 2 | |
| `filesystem/iso9660.ksy` | 1 | 0 | 1 | |
| `filesystem/luks.ksy` | 3 | 18 | 2 | |
| `filesystem/lvm2.ksy` | | | | `expr/field of a structure` |
| `filesystem/mbr_partition_table.ksy` | 3 | 12 | 0 | |
| `filesystem/tplink_minifs.ksy` | | | | `expr/array: last`, `expr/cast`, `expr/field of a structure`, `expr/instance read at a position` |
| `filesystem/tr_dos_image.ksy` | | | | `expr/field of a structure` |
| `filesystem/ubifs.ksy` | 1 | 0 | 6 | |
| `filesystem/vdi.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `filesystem/vfat.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `filesystem/vmware_vmdk.ksy` | | | | `type/bit field` |
| `filesystem/zx_spectrum_tap.ksy` | | | | `expr/field of a structure` |
| `firmware/andes_firmware.ksy` | | | | `expr/field of a structure` |
| `firmware/broadcom_trx.ksy` | 1 | 0 | 2 | |
| `firmware/dfu.ksy` | | | | `expr/array`, `expr/instance read at a position`, `valid/on bytes` |
| `firmware/ines.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `firmware/uf2.ksy` | | | | `expr/field of a structure`, `expr/method: _sizeof`, `type/bit field` |
| `firmware/uimage.ksy` | | | | `expr/field of a structure`, `expr/instance read at a position` |
| `font/grub2_font.ksy` | | | | `expr/a string as a value`, `expr/field of a structure`, `expr/string`, `switch/case that is not an integer` |
| `font/pcf_font.ksy` | | | | `type/bit field` |
| `font/ttf.ksy` | | | | `expr/field of a structure` |
| `game/allegro_dat.ksy` | | | | `expr/a string as a value`, `expr/array: last`, `expr/field of a structure`, `expr/string`, `switch/case that is not an integer` |
| `game/doom_wad.ksy` | 1 | 3 | 1 | |
| `game/dune_2_pak.ksy` | | | | `expr/instance read at a position` |
| `game/fallout2_dat.ksy` | 1 | 0 | 2 | |
| `game/fallout_dat.ksy` | 4 | 18 | 1 | |
| `game/ftl_dat.ksy` | 2 | 3 | 1 | |
| `game/gran_turismo_vol.ksy` | 1 | 5 | 1 | |
| `game/heaps_pak.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `game/heroes_of_might_and_magic_agg.ksy` | 2 | 6 | 2 | |
| `game/heroes_of_might_and_magic_bmp.ksy` | 1 | 4 | 0 | |
| `game/minecraft_nbt.ksy` | | | | `expr/field of a structure`, `expr/instance read at a position` |
| `game/quake2_md2.ksy` | 1 | 17 | 5 | |
| `game/quake_mdl.ksy` | | | | `expr/field of a structure` |
| `game/quake_pak.ksy` | 1 | 3 | 1 | |
| `game/renderware_binary_stream.ksy` | | | | `type/bit field` |
| `game/saints_row_2_vpp_pc.ksy` | 1 | 12 | 3 | |
| `game/warcraft_2_pud.ksy` | | | | `expr/a string as a value`, `switch/case that is not an integer` |
| `geospatial/shapefile_index.ksy` | 5 | 20 | 0 | |
| `geospatial/shapefile_main.ksy` | 21 | 102 | 0 | |
| `hardware/dtb.ksy` | 1 | 10 | 3 | |
| `hardware/edid.ksy` | | | | `type/bit field` |
| `hardware/mifare/mifare_classic.ksy` | | | | `type/bit field` |
| `image/bmp.ksy` | | | | `expr/division by other than a power of two`, `expr/field of a structure`, `expr/method: _sizeof` |
| `image/dicom.ksy` | | | | `expr/a string as a value`, `expr/array`, `expr/bytes as a value`, `expr/field of a structure`, `expr/string` |
| `image/exif.ksy` | 2 | 4 | 1 | |
| `image/gif.ksy` | | | | `expr/field of a structure` |
| `image/gimp_brush.ksy` | | | | `expr/method: _sizeof` |
| `image/icc_4.ksy` | | | | `type/bit field` |
| `image/ico.ksy` | 2 | 11 | 2 | |
| `image/jpeg.ksy` | | | | `expr/a string as a value`, `switch/case that is not an integer` |
| `image/nitf.ksy` | | | | `expr/a string as a value`, `expr/element of an array`, `expr/field of a structure`, `expr/method: substring`, `expr/string` |
| `image/pcx.ksy` | 2 | 18 | 1 | |
| `image/pcx_dcx.ksy` | | | | `expr/field of a structure` |
| `image/pif.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `image/png.ksy` | | | | `expr/field of a structure`, `expr/method: to_s`, `expr/string`, `process/zlib`, `switch/case that is not an integer`, `type/bit field`, `valid/on a string`, `valid/on bytes` |
| `image/psx_tim.ksy` | 2 | 10 | 0 | |
| `image/tga.ksy` | 1 | 14 | 1 | |
| `image/webp.ksy` | | | | `expr/bytes: _sizeof`, `type/bit field`, `valid/on a bit field` |
| `image/wmf.ksy` | | | | `expr/field of a structure` |
| `image/xwd.ksy` | | | | `expr/field of a structure` |
| `log/aix_utmp.ksy` | 3 | 14 | 0 | |
| `log/glibc_utmp.ksy` | 3 | 14 | 0 | |
| `log/hashcat_restore.ksy` | 1 | 9 | 0 | |
| `log/mcap.ksy` | | | | `expr/field of a structure`, `switch/case that is not an integer` |
| `log/sudoers_ts.ksy` | | | | `type/bit field` |
| `log/systemd_journal.ksy` | | | | `expr/field of a structure`, `expr/instance read at a position` |
| `log/windows_evt_log.ksy` | | | | `type/bit field` |
| `machine_code/code_6502.ksy` | 2 | 3 | 0 | |
| `macos/compressed_resource.ksy` | | | | `expr/field of a structure` |
| `macos/ds_store.ksy` | 2 | 7 | 1 | |
| `macos/mac_os_resource_snd.ksy` | | | | `type/bit field` |
| `macos/resource_compression/dcmp_0.ksy` | | | | `expr/field of a structure` |
| `macos/resource_compression/dcmp_1.ksy` | | | | `expr/field of a structure` |
| `macos/resource_compression/dcmp_2.ksy` | | | | `expr/element of an array`, `expr/instance read at a position`, `type/bit field` |
| `macos/resource_compression/dcmp_variable_length_integer.ksy` | 1 | 2 | 0 | |
| `macos/resource_fork.ksy` | 2 | 7 | 2 | |
| `media/android_opengl_shaders_cache.ksy` | 5 | 18 | 0 | |
| `media/au.ksy` | | | | `expr/bytes: _sizeof`, `expr/method: _sizeof` |
| `media/avi.ksy` | 7 | 39 | 0 | |
| `media/blender_blend.ksy` | | | | `expr/a string as a value`, `expr/field of a structure`, `switch/case that is not an integer` |
| `media/creative_voice_file.ksy` | 8 | 25 | 0 | |
| `media/genmidi_op2.ksy` | 4 | 18 | 0 | |
| `media/id3v1_1.ksy` | 1 | 0 | 1 | |
| `media/id3v2_3.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `media/id3v2_4.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `media/magicavoxel_vox.ksy` | 9 | 35 | 0 | |
| `media/ogg.ksy` | | | | `expr/element of an array`, `type/bit field` |
| `media/quicktime_mov.ksy` | 9 | 45 | 0 | |
| `media/standard_midi_file.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `media/stl.ksy` | 3 | 9 | 0 | |
| `media/tracker_modules/fasttracker_xm_module.ksy` | | | | `expr/element of an array`, `expr/field of a structure`, `expr/member of a parameter`, `type/bit field` |
| `media/tracker_modules/s3m.ksy` | | | | `type/bit field` |
| `media/vp8_duck_ivf.ksy` | 3 | 15 | 0 | |
| `media/wav.ksy` | 3 | 5 | 2 | |
| `ml/gguf.ksy` | | | | `expr/array: last`, `expr/array: size`, `expr/cast`, `expr/element of an array`, `expr/instance read at a position`, `expr/remainder by other than a power of two`, `valid/on a structure` |
| `network/bitcoin_transaction.ksy` | 6 | 30 | 0 | |
| `network/dime_message.ksy` | | | | `type/bit field` |
| `network/dns_packet.ksy` | | | | `expr/field of a structure` |
| `network/ethernet_frame.ksy` | | | | `expr/a bit field as a value`, `type/bit field` |
| `network/hccap.ksy` | 3 | 10 | 1 | |
| `network/hccapx.ksy` | | | | `type/bit field` |
| `network/icmp_packet.ksy` | 4 | 13 | 0 | |
| `network/ipv4_packet.ksy` | | | | `expr/a bit field as a value`, `type/bit field` |
| `network/ipv6_packet.ksy` | | | | `expr/a bit field as a value`, `type/bit field` |
| `network/microsoft_network_monitor_v2.ksy` | 2 | 25 | 1 | |
| `network/packet_ppi.ksy` | | | | `expr/a bit field as a value`, `expr/field of a structure`, `type/bit field` |
| `network/pcap.ksy` | | | | `expr/a bit field as a value`, `expr/field of a structure`, `type/bit field` |
| `network/protocol_body.ksy` | | | | `expr/a bit field as a value`, `type/bit field` |
| `network/rtcp_payload.ksy` | | | | `expr/a bit field as a value`, `type/bit field` |
| `network/rtp_packet.ksy` | | | | `expr/a bit field as a value`, `expr/instance read at a position`, `type/bit field` |
| `network/rtpdump.ksy` | | | | `expr/a bit field as a value`, `expr/instance read at a position`, `type/bit field` |
| `network/some_ip/some_ip.ksy` | | | | `expr/a bit field as a value`, `expr/field of a structure`, `type/bit field` |
| `network/some_ip/some_ip_container.ksy` | | | | `expr/a bit field as a value`, `expr/field of a structure`, `type/bit field` |
| `network/some_ip/some_ip_sd.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `network/some_ip/some_ip_sd_entries.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `network/some_ip/some_ip_sd_options.ksy` | | | | `expr/field of a structure` |
| `network/tcp_segment.ksy` | | | | `expr/a bit field as a value`, `type/bit field` |
| `network/tls_client_hello.ksy` | 12 | 30 | 0 | |
| `network/udp_datagram.ksy` | 1 | 5 | 0 | |
| `network/websocket.ksy` | | | | `expr/a bit field as a value`, `expr/field of a structure`, `type/bit field` |
| `scientific/nt_mdt/nt_mdt.ksy` | | | | `expr/element of an array`, `type/bit field` |
| `scientific/nt_mdt/nt_mdt_pal.ksy` | | | | `expr/element of an array` |
| `scientific/spectroscopy/avantes_roh60.ksy` | | | | `expr/a float as a value` |
| `scientific/spectroscopy/specpr.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `security/efivar_signature_list.ksy` | | | | `expr/division by other than a power of two`, `type/bit field` |
| `security/openpgp_message.ksy` | | | | `expr/a bit field as a value`, `expr/field of a structure`, `type/bit field` |
| `security/ssh_public_key.ksy` | | | | `expr/field of a structure`, `switch/case that is not an integer` |
| `serialization/asn1/asn1_der.ksy` | | | | `expr/field of a structure` |
| `serialization/bson.ksy` | | | | `type/bit field` |
| `serialization/chrome_pak.ksy` | | | | `expr/field of a structure` |
| `serialization/google_protobuf.ksy` | | | | `expr/element of an array`, `expr/field of a structure`, `type/bit field`, `valid/on a bit field` |
| `serialization/microsoft_cfb.ksy` | 2 | 19 | 2 | |
| `serialization/msgpack.ksy` | 2 | 16 | 0 | |
| `serialization/php_serialized_value.ksy` | | | | `expr/a string as a value` |
| `serialization/python_pickle.ksy` | | | | `expr/field of a structure` |
| `serialization/ruby_marshal.ksy` | | | | `expr/field of a structure` |
| `windows/regf.ksy` | | | | `expr/a string as a value`, `switch/case that is not an integer` |
| `windows/windows_lnk_file.ksy` | | | | `expr/field of a structure`, `type/bit field` |
| `windows/windows_minidump.ksy` | 1 | 8 | 1 | |
| `windows/windows_resource_file.ksy` | 4 | 17 | 1 | |
| `windows/windows_shell_items.ksy` | | | | `expr/field of a structure` |
| `windows/windows_systemtime.ksy` | 1 | 8 | 0 | |
