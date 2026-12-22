# Descriptions lowered to plans

- Source: https://github.com/kaitai-io/kaitai_struct_formats
- Revision: `8654656f8d7e1248714618d9c174d7a2d7f4d1c9`
- Descriptions read: 194
- Lowered: 128 (66.0 %)
- Lowered with nothing left unread: 66 (34.0 %)
- Refused: 66
- Not read: 0

## What stands in the way

"Alone" counts the descriptions that nothing else stops.

| Construct | Descriptions | Places | Alone |
|---|---:|---:|---:|
| `expr/element of an array` | 15 | 29 | 5 |
| `expr/instance read at a position` | 15 | 21 | 8 |
| `expr/_sizeof` | 14 | 16 | 6 |
| `expr/a string as a value` | 14 | 43 | 1 |
| `switch/case that is not an integer` | 11 | 11 | 0 |
| `expr/string` | 8 | 27 | 0 |
| `expr/cast` | 7 | 10 | 1 |
| `valid/on bytes` | 7 | 11 | 0 |
| `expr/array` | 4 | 7 | 0 |
| `expr/array: last` | 4 | 6 | 0 |
| `expr/bytes as a value` | 4 | 5 | 0 |
| `expr/division by other than a power of two` | 4 | 4 | 1 |
| `valid/on a string` | 4 | 4 | 1 |
| `bits/under a condition` | 3 | 7 | 1 |
| `expr/array: size` | 3 | 3 | 0 |
| `expr/remainder by other than a power of two` | 3 | 4 | 0 |
| `process/zlib` | 3 | 7 | 1 |
| `type/parameters on the first type` | 3 | 3 | 1 |
| `valid/on a structure` | 3 | 27 | 0 |
| `bits/in a choice of types` | 2 | 2 | 0 |
| `bits/repeated` | 2 | 2 | 1 |
| `expr/a float as a value` | 1 | 1 | 1 |
| `expr/bytes: first` | 1 | 1 | 0 |
| `expr/bytes: last` | 1 | 1 | 0 |
| `expr/field that is not read yet` | 1 | 1 | 0 |
| `expr/member of a parameter` | 1 | 1 | 0 |
| `expr/method: substring` | 1 | 2 | 0 |
| `expr/method: to_s` | 1 | 2 | 0 |
| `switch/case that is not a constant` | 1 | 1 | 0 |

## Descriptions

| Description | Rules | Fields | Instances unread | In the way |
|---|---:|---:|---:|---|
| `3d/gltf_binary.ksy` | 5 | 10 | 0 | |
| `archive/android_bootldr_asus.ksy` | | | | `valid/on a string` |
| `archive/android_bootldr_huawei.ksy` | | | | `expr/_sizeof` |
| `archive/android_bootldr_qcom.ksy` | 2 | 7 | 1 | |
| `archive/android_dto.ksy` | 3 | 15 | 1 | |
| `archive/android_img.ksy` | | | | `expr/_sizeof`, `expr/instance read at a position`, `expr/remainder by other than a power of two`, `valid/on bytes` |
| `archive/android_sparse.ksy` | | | | `expr/_sizeof` |
| `archive/cpio_old_le.ksy` | | | | `expr/array`, `expr/bytes as a value` |
| `archive/gzip.ksy` | 6 | 26 | 0 | |
| `archive/lzh.ksy` | 8 | 27 | 0 | |
| `archive/mozilla_mar.ksy` | | | | `expr/_sizeof` |
| `archive/nix_nar.ksy` | | | | `expr/a string as a value`, `expr/string`, `switch/case that is not an integer`, `valid/on a structure`, `valid/on bytes` |
| `archive/phar_without_stub.ksy` | | | | `expr/element of an array` |
| `archive/rar.ksy` | 8 | 31 | 0 | |
| `archive/respack.ksy` | 2 | 6 | 0 | |
| `archive/rpm.ksy` | | | | `expr/element of an array` |
| `archive/xar.ksy` | | | | `expr/_sizeof`, `process/zlib`, `valid/on a string` |
| `archive/zchunk.ksy` | | | | `expr/array: size`, `expr/cast`, `expr/element of an array`, `valid/on a structure`, `valid/on bytes` |
| `archive/zip.ksy` | 19 | 90 | 1 | |
| `archive/zisofs.ksy` | | | | `expr/division by other than a power of two`, `expr/remainder by other than a power of two` |
| `cad/monomakh_sapr_chg.ksy` | 2 | 5 | 0 | |
| `common/bcd.ksy` | | | | `bits/in a choice of types`, `type/parameters on the first type` |
| `common/bytes_with_io.ksy` | 1 | 1 | 0 | |
| `common/dos_datetime.ksy` | 3 | 8 | 0 | |
| `common/riff.ksy` | 3 | 5 | 2 | |
| `common/utf16_with_bom.ksy` | | | | `expr/array`, `expr/bytes as a value`, `valid/on bytes` |
| `common/utf8_string.ksy` | | | | `expr/instance read at a position` |
| `common/vlq_base128_be.ksy` | 2 | 3 | 0 | |
| `common/vlq_base128_le.ksy` | | | | `expr/cast`, `expr/element of an array` |
| `database/dbf.ksy` | | | | `expr/_sizeof`, `expr/array: size`, `expr/element of an array` |
| `database/gettext_mo.ksy` | | | | `expr/bytes as a value`, `switch/case that is not a constant` |
| `database/sqlite3.ksy` | 3 | 32 | 1 | |
| `database/tsm.ksy` | 2 | 3 | 1 | |
| `executable/android_nanoapp_header.ksy` | 1 | 9 | 0 | |
| `executable/dex.ksy` | 2 | 25 | 9 | |
| `executable/dos_mz.ksy` | | | | `expr/_sizeof`, `valid/on a string` |
| `executable/elf.ksy` | 2 | 21 | 3 | |
| `executable/java_class.ksy` | | | | `expr/cast`, `expr/element of an array`, `switch/case that is not an integer`, `valid/on bytes` |
| `executable/mach_o.ksy` | 30 | 143 | 12 | |
| `executable/mach_o_fat.ksy` | 2 | 8 | 1 | |
| `executable/microsoft_pe.ksy` | 2 | 4 | 1 | |
| `executable/python_pyc_27.ksy` | 13 | 33 | 0 | |
| `executable/swf.ksy` | | | | `process/zlib` |
| `executable/uefi_te.ksy` | 5 | 25 | 1 | |
| `filesystem/amlogic_emmc_partitions.ksy` | 3 | 13 | 0 | |
| `filesystem/android_super.ksy` | 1 | 0 | 1 | |
| `filesystem/apm_partition_table.ksy` | 1 | 0 | 2 | |
| `filesystem/apple_single_double.ksy` | 2 | 8 | 1 | |
| `filesystem/btrfs_stream.ksy` | 8 | 16 | 0 | |
| `filesystem/cramfs.ksy` | 4 | 18 | 3 | |
| `filesystem/ext2.ksy` | 1 | 0 | 1 | |
| `filesystem/gpt_partition_table.ksy` | 1 | 0 | 2 | |
| `filesystem/iso9660.ksy` | 1 | 0 | 1 | |
| `filesystem/luks.ksy` | 3 | 18 | 2 | |
| `filesystem/lvm2.ksy` | 8 | 19 | 2 | |
| `filesystem/mbr_partition_table.ksy` | 3 | 12 | 0 | |
| `filesystem/tplink_minifs.ksy` | | | | `expr/array: last`, `expr/cast`, `expr/instance read at a position` |
| `filesystem/tr_dos_image.ksy` | | | | `expr/instance read at a position` |
| `filesystem/ubifs.ksy` | 1 | 0 | 6 | |
| `filesystem/vdi.ksy` | 7 | 36 | 2 | |
| `filesystem/vfat.ksy` | 5 | 40 | 2 | |
| `filesystem/vmware_vmdk.ksy` | 2 | 23 | 3 | |
| `filesystem/zx_spectrum_tap.ksy` | 6 | 18 | 0 | |
| `firmware/andes_firmware.ksy` | 2 | 9 | 0 | |
| `firmware/broadcom_trx.ksy` | 1 | 0 | 2 | |
| `firmware/dfu.ksy` | | | | `expr/array`, `expr/instance read at a position`, `valid/on bytes` |
| `firmware/ines.ksy` | 8 | 35 | 0 | |
| `firmware/uf2.ksy` | | | | `expr/_sizeof`, `expr/bytes: first`, `expr/bytes: last`, `expr/element of an array` |
| `firmware/uimage.ksy` | | | | `expr/instance read at a position` |
| `font/grub2_font.ksy` | | | | `expr/a string as a value`, `expr/string`, `switch/case that is not an integer` |
| `font/pcf_font.ksy` | 3 | 14 | 1 | |
| `font/ttf.ksy` | 4 | 13 | 1 | |
| `game/allegro_dat.ksy` | | | | `expr/a string as a value`, `expr/array: last`, `expr/string`, `switch/case that is not an integer` |
| `game/doom_wad.ksy` | 1 | 3 | 1 | |
| `game/dune_2_pak.ksy` | | | | `expr/instance read at a position` |
| `game/fallout2_dat.ksy` | 1 | 0 | 2 | |
| `game/fallout_dat.ksy` | 4 | 18 | 1 | |
| `game/ftl_dat.ksy` | 2 | 3 | 1 | |
| `game/gran_turismo_vol.ksy` | 1 | 5 | 1 | |
| `game/heaps_pak.ksy` | 6 | 18 | 1 | |
| `game/heroes_of_might_and_magic_agg.ksy` | 2 | 6 | 2 | |
| `game/heroes_of_might_and_magic_bmp.ksy` | 1 | 4 | 0 | |
| `game/minecraft_nbt.ksy` | | | | `expr/instance read at a position` |
| `game/quake2_md2.ksy` | 1 | 17 | 5 | |
| `game/quake_mdl.ksy` | 9 | 44 | 0 | |
| `game/quake_pak.ksy` | 1 | 3 | 1 | |
| `game/renderware_binary_stream.ksy` | 19 | 64 | 0 | |
| `game/saints_row_2_vpp_pc.ksy` | 1 | 12 | 3 | |
| `game/warcraft_2_pud.ksy` | | | | `expr/a string as a value`, `switch/case that is not an integer` |
| `geospatial/shapefile_index.ksy` | 5 | 20 | 0 | |
| `geospatial/shapefile_main.ksy` | 21 | 102 | 0 | |
| `hardware/dtb.ksy` | 1 | 10 | 3 | |
| `hardware/edid.ksy` | 4 | 53 | 1 | |
| `hardware/mifare/mifare_classic.ksy` | | | | `bits/repeated` |
| `image/bmp.ksy` | | | | `expr/_sizeof`, `expr/division by other than a power of two` |
| `image/dicom.ksy` | | | | `expr/a string as a value`, `expr/array`, `expr/bytes as a value`, `expr/string` |
| `image/exif.ksy` | 2 | 4 | 1 | |
| `image/gif.ksy` | 14 | 41 | 0 | |
| `image/gimp_brush.ksy` | | | | `expr/_sizeof` |
| `image/icc_4.ksy` | 10 | 48 | 1 | |
| `image/ico.ksy` | 2 | 11 | 2 | |
| `image/jpeg.ksy` | | | | `expr/a string as a value`, `switch/case that is not an integer` |
| `image/nitf.ksy` | | | | `expr/a string as a value`, `expr/element of an array`, `expr/method: substring`, `expr/string` |
| `image/pcx.ksy` | 2 | 18 | 1 | |
| `image/pcx_dcx.ksy` | 2 | 3 | 1 | |
| `image/pif.ksy` | | | | `bits/in a choice of types`, `expr/_sizeof` |
| `image/png.ksy` | | | | `expr/method: to_s`, `expr/string`, `process/zlib`, `switch/case that is not an integer`, `valid/on a string`, `valid/on bytes` |
| `image/psx_tim.ksy` | 2 | 10 | 0 | |
| `image/tga.ksy` | 1 | 14 | 1 | |
| `image/webp.ksy` | | | | `expr/_sizeof`, `expr/division by other than a power of two` |
| `image/wmf.ksy` | 13 | 39 | 0 | |
| `image/xwd.ksy` | 3 | 34 | 0 | |
| `log/aix_utmp.ksy` | 3 | 14 | 0 | |
| `log/glibc_utmp.ksy` | 3 | 14 | 0 | |
| `log/hashcat_restore.ksy` | 1 | 9 | 0 | |
| `log/mcap.ksy` | | | | `expr/a string as a value`, `switch/case that is not an integer` |
| `log/sudoers_ts.ksy` | 6 | 25 | 0 | |
| `log/systemd_journal.ksy` | | | | `expr/instance read at a position` |
| `log/windows_evt_log.ksy` | 6 | 41 | 2 | |
| `machine_code/code_6502.ksy` | 2 | 3 | 0 | |
| `macos/compressed_resource.ksy` | | | | `expr/_sizeof` |
| `macos/ds_store.ksy` | 2 | 7 | 1 | |
| `macos/mac_os_resource_snd.ksy` | 3 | 12 | 1 | |
| `macos/resource_compression/dcmp_0.ksy` | 12 | 21 | 0 | |
| `macos/resource_compression/dcmp_1.ksy` | 9 | 12 | 0 | |
| `macos/resource_compression/dcmp_2.ksy` | | | | `bits/repeated`, `expr/element of an array`, `expr/instance read at a position`, `type/parameters on the first type` |
| `macos/resource_compression/dcmp_variable_length_integer.ksy` | 1 | 2 | 0 | |
| `macos/resource_fork.ksy` | 2 | 7 | 2 | |
| `media/android_opengl_shaders_cache.ksy` | 5 | 18 | 0 | |
| `media/au.ksy` | | | | `expr/_sizeof` |
| `media/avi.ksy` | 7 | 39 | 0 | |
| `media/blender_blend.ksy` | | | | `expr/a string as a value`, `switch/case that is not an integer` |
| `media/creative_voice_file.ksy` | 8 | 25 | 0 | |
| `media/genmidi_op2.ksy` | 4 | 18 | 0 | |
| `media/id3v1_1.ksy` | 1 | 0 | 1 | |
| `media/id3v2_3.ksy` | | | | `expr/a string as a value`, `expr/string` |
| `media/id3v2_4.ksy` | | | | `expr/a string as a value`, `expr/field that is not read yet`, `expr/string` |
| `media/magicavoxel_vox.ksy` | 9 | 35 | 0 | |
| `media/ogg.ksy` | | | | `expr/element of an array` |
| `media/quicktime_mov.ksy` | 9 | 45 | 0 | |
| `media/standard_midi_file.ksy` | | | | `expr/cast` |
| `media/stl.ksy` | 3 | 9 | 0 | |
| `media/tracker_modules/fasttracker_xm_module.ksy` | | | | `expr/element of an array`, `expr/member of a parameter` |
| `media/tracker_modules/s3m.ksy` | 5 | 33 | 2 | |
| `media/vp8_duck_ivf.ksy` | 3 | 15 | 0 | |
| `media/wav.ksy` | 3 | 5 | 2 | |
| `ml/gguf.ksy` | | | | `expr/array: last`, `expr/array: size`, `expr/cast`, `expr/element of an array`, `expr/instance read at a position`, `expr/remainder by other than a power of two`, `valid/on a structure` |
| `network/bitcoin_transaction.ksy` | 6 | 30 | 0 | |
| `network/dime_message.ksy` | 6 | 24 | 0 | |
| `network/dns_packet.ksy` | 14 | 43 | 1 | |
| `network/ethernet_frame.ksy` | 16 | 78 | 0 | |
| `network/hccap.ksy` | 3 | 10 | 1 | |
| `network/hccapx.ksy` | 2 | 17 | 0 | |
| `network/icmp_packet.ksy` | 4 | 13 | 0 | |
| `network/ipv4_packet.ksy` | 14 | 69 | 0 | |
| `network/ipv6_packet.ksy` | 14 | 69 | 0 | |
| `network/microsoft_network_monitor_v2.ksy` | 2 | 25 | 1 | |
| `network/packet_ppi.ksy` | 26 | 134 | 0 | |
| `network/pcap.ksy` | 29 | 148 | 0 | |
| `network/protocol_body.ksy` | | | | `type/parameters on the first type` |
| `network/rtcp_payload.ksy` | 13 | 44 | 2 | |
| `network/rtp_packet.ksy` | | | | `expr/instance read at a position` |
| `network/rtpdump.ksy` | | | | `expr/instance read at a position` |
| `network/some_ip/some_ip.ksy` | | | | `bits/under a condition`, `expr/instance read at a position` |
| `network/some_ip/some_ip_container.ksy` | | | | `bits/under a condition`, `expr/instance read at a position` |
| `network/some_ip/some_ip_sd.ksy` | 21 | 73 | 0 | |
| `network/some_ip/some_ip_sd_entries.ksy` | 5 | 18 | 0 | |
| `network/some_ip/some_ip_sd_options.ksy` | 14 | 45 | 0 | |
| `network/tcp_segment.ksy` | 2 | 20 | 0 | |
| `network/tls_client_hello.ksy` | 12 | 30 | 0 | |
| `network/udp_datagram.ksy` | 1 | 5 | 0 | |
| `network/websocket.ksy` | 4 | 16 | 0 | |
| `scientific/nt_mdt/nt_mdt.ksy` | | | | `expr/element of an array` |
| `scientific/nt_mdt/nt_mdt_pal.ksy` | | | | `expr/element of an array` |
| `scientific/spectroscopy/avantes_roh60.ksy` | | | | `expr/a float as a value` |
| `scientific/spectroscopy/specpr.ksy` | 10 | 49 | 0 | |
| `security/efivar_signature_list.ksy` | | | | `expr/division by other than a power of two` |
| `security/openpgp_message.ksy` | | | | `bits/under a condition` |
| `security/ssh_public_key.ksy` | | | | `expr/a string as a value`, `switch/case that is not an integer` |
| `serialization/asn1/asn1_der.ksy` | 6 | 11 | 0 | |
| `serialization/bson.ksy` | 14 | 36 | 0 | |
| `serialization/chrome_pak.ksy` | 4 | 13 | 1 | |
| `serialization/google_protobuf.ksy` | | | | `expr/array: last`, `expr/cast`, `expr/element of an array` |
| `serialization/microsoft_cfb.ksy` | 2 | 19 | 2 | |
| `serialization/msgpack.ksy` | 2 | 16 | 0 | |
| `serialization/php_serialized_value.ksy` | | | | `expr/a string as a value` |
| `serialization/python_pickle.ksy` | 21 | 33 | 0 | |
| `serialization/ruby_marshal.ksy` | 11 | 26 | 0 | |
| `windows/regf.ksy` | | | | `expr/a string as a value`, `switch/case that is not an integer` |
| `windows/windows_lnk_file.ksy` | 15 | 64 | 2 | |
| `windows/windows_minidump.ksy` | 1 | 8 | 1 | |
| `windows/windows_resource_file.ksy` | 4 | 17 | 1 | |
| `windows/windows_shell_items.ksy` | 6 | 13 | 0 | |
| `windows/windows_systemtime.ksy` | 1 | 8 | 0 | |
