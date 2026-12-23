# Descriptions lowered to plans

- Source: https://github.com/kaitai-io/kaitai_struct_formats
- Revision: `8654656f8d7e1248714618d9c174d7a2d7f4d1c9`
- Descriptions read: 194
- Lowered: 178 (91.8 %)
- Lowered with nothing left unread: 149 (76.8 %)
- Refused: 16
- Not read: 0

## What stands in the way

"Alone" counts the descriptions that nothing else stops.

| Construct | Descriptions | Places | Alone |
|---|---:|---:|---:|
| `process/zlib` | 3 | 7 | 2 |
| `type/more than 16 values kept` | 3 | 5 | 1 |
| `type/parameters on the first type` | 3 | 3 | 2 |
| `valid/on a structure` | 3 | 27 | 0 |
| `expr/element of bytes` | 2 | 2 | 0 |
| `expr/member of a parameter` | 2 | 2 | 0 |
| `expr/method: substring` | 2 | 3 | 0 |
| `expr/string: to_i` | 2 | 30 | 1 |
| `expr/a float as a value` | 1 | 1 | 1 |
| `expr/a structure as a value` | 1 | 1 | 0 |
| `expr/bytes: first` | 1 | 1 | 0 |
| `expr/bytes: last` | 1 | 1 | 0 |
| `expr/bytes: max` | 1 | 3 | 0 |
| `expr/bytes: size` | 1 | 3 | 0 |
| `expr/division handed to another structure` | 1 | 1 | 0 |
| `expr/element of a list written out` | 1 | 2 | 0 |
| `expr/field that is not read yet` | 1 | 1 | 1 |
| `expr/method: to_s` | 1 | 2 | 0 |
| `expr/string: length` | 1 | 1 | 0 |

## What keeps instances unread

"Alone" counts the descriptions in which nothing else keeps an instance unread.

| Construct | Descriptions | Instances | Alone |
|---|---:|---:|---:|
| `instance/with no position` | 6 | 10 | 3 |
| `expr/field that is not read yet` | 5 | 9 | 3 |
| `expr/division handed to another structure` | 4 | 5 | 3 |
| `type/more than 16 values kept` | 3 | 3 | 1 |
| `expr/_sizeof of what has no fixed size` | 2 | 5 | 1 |
| `expr/a structure as a value` | 2 | 3 | 0 |
| `expr/element read again inside itself` | 2 | 2 | 2 |
| `instance/defined by itself` | 2 | 2 | 2 |
| `instance/io that is not the stream of a structure` | 2 | 4 | 2 |
| `plan/nested more than 32 deep` | 2 | 2 | 0 |
| `expr/array: max` | 1 | 1 | 1 |
| `expr/element of an array` | 1 | 1 | 1 |
| `expr/member of a parameter` | 1 | 1 | 0 |
| `expr/string: length` | 1 | 1 | 1 |
| `expr/string: to_i` | 1 | 1 | 1 |
| `process/zlib` | 1 | 1 | 1 |
| `valid/on a structure` | 1 | 6 | 1 |

## Descriptions

| Description | Rules | Fields | Instances unread | In the way |
|---|---:|---:|---:|---|
| `3d/gltf_binary.ksy` | 5 | 12 | 0 | |
| `archive/android_bootldr_asus.ksy` | 2 | 13 | 0 | |
| `archive/android_bootldr_huawei.ksy` | 6 | 16 | 0 | |
| `archive/android_bootldr_qcom.ksy` | 4 | 11 | 0 | |
| `archive/android_dto.ksy` | 4 | 18 | 0 | |
| `archive/android_img.ksy` | 7 | 49 | 0 | |
| `archive/android_sparse.ksy` | 6 | 21 | 0 | |
| `archive/cpio_old_le.ksy` | 4 | 22 | 0 | |
| `archive/gzip.ksy` | 6 | 27 | 0 | |
| `archive/lzh.ksy` | 8 | 28 | 0 | |
| `archive/mozilla_mar.ksy` | 8 | 28 | 0 | |
| `archive/nix_nar.ksy` | | | | `expr/bytes: max`, `expr/bytes: size`, `valid/on a structure` |
| `archive/phar_without_stub.ksy` | 8 | 33 | 1 | `expr/string: to_i` |
| `archive/rar.ksy` | 8 | 33 | 0 | |
| `archive/respack.ksy` | 2 | 6 | 0 | |
| `archive/rpm.ksy` | | | | `type/more than 16 values kept` |
| `archive/xar.ksy` | | | | `process/zlib` |
| `archive/zchunk.ksy` | | | | `expr/element of bytes`, `type/more than 16 values kept`, `valid/on a structure` |
| `archive/zip.ksy` | 20 | 96 | 0 | |
| `archive/zisofs.ksy` | 2 | 8 | 1 | `instance/with no position` |
| `cad/monomakh_sapr_chg.ksy` | 2 | 6 | 0 | |
| `common/bcd.ksy` | | | | `type/parameters on the first type` |
| `common/bytes_with_io.ksy` | 1 | 1 | 0 | |
| `common/dos_datetime.ksy` | 3 | 8 | 0 | |
| `common/riff.ksy` | 8 | 22 | 1 | `expr/element of an array` |
| `common/utf16_with_bom.ksy` | 1 | 3 | 0 | |
| `common/utf8_string.ksy` | 3 | 4 | 0 | |
| `common/vlq_base128_be.ksy` | 2 | 4 | 0 | |
| `common/vlq_base128_le.ksy` | 2 | 4 | 0 | |
| `database/dbf.ksy` | 7 | 41 | 0 | |
| `database/gettext_mo.ksy` | 9 | 28 | 0 | |
| `database/sqlite3.ksy` | 3 | 33 | 1 | `expr/a structure as a value`, `expr/member of a parameter` |
| `database/tsm.ksy` | 7 | 20 | 0 | |
| `executable/android_nanoapp_header.ksy` | 1 | 9 | 0 | |
| `executable/dex.ksy` | 24 | 117 | 1 | `type/more than 16 values kept` |
| `executable/dos_mz.ksy` | 5 | 22 | 0 | |
| `executable/elf.ksy` | 17 | 130 | 7 | `expr/_sizeof of what has no fixed size`, `expr/field that is not read yet`, `instance/with no position` |
| `executable/java_class.ksy` | 29 | 93 | 0 | |
| `executable/mach_o.ksy` | 76 | 301 | 2 | `instance/with no position`, `plan/nested more than 32 deep` |
| `executable/mach_o_fat.ksy` | 78 | 311 | 2 | `instance/with no position`, `plan/nested more than 32 deep` |
| `executable/microsoft_pe.ksy` | 15 | 103 | 1 | `instance/defined by itself` |
| `executable/python_pyc_27.ksy` | 13 | 36 | 0 | |
| `executable/swf.ksy` | | | | `process/zlib` |
| `executable/uefi_te.ksy` | 6 | 27 | 0 | |
| `filesystem/amlogic_emmc_partitions.ksy` | 3 | 14 | 0 | |
| `filesystem/android_super.ksy` | 10 | 54 | 0 | |
| `filesystem/apm_partition_table.ksy` | 3 | 24 | 0 | |
| `filesystem/apple_single_double.ksy` | 5 | 18 | 0 | |
| `filesystem/btrfs_stream.ksy` | 8 | 20 | 0 | |
| `filesystem/cramfs.ksy` | 7 | 26 | 0 | |
| `filesystem/ext2.ksy` | 1 | 0 | 1 | `expr/division handed to another structure` |
| `filesystem/gpt_partition_table.ksy` | 4 | 24 | 0 | |
| `filesystem/iso9660.ksy` | 14 | 83 | 0 | |
| `filesystem/luks.ksy` | 4 | 21 | 0 | |
| `filesystem/lvm2.ksy` | 12 | 36 | 0 | |
| `filesystem/mbr_partition_table.ksy` | 3 | 13 | 0 | |
| `filesystem/tplink_minifs.ksy` | 13 | 43 | 2 | `expr/field that is not read yet` |
| `filesystem/tr_dos_image.ksy` | 9 | 35 | 0 | |
| `filesystem/ubifs.ksy` | 1 | 0 | 6 | `valid/on a structure` |
| `filesystem/vdi.ksy` | 11 | 43 | 1 | `expr/division handed to another structure` |
| `filesystem/vfat.ksy` | 6 | 42 | 1 | `expr/division handed to another structure` |
| `filesystem/vmware_vmdk.ksy` | 3 | 26 | 0 | |
| `filesystem/zx_spectrum_tap.ksy` | 6 | 19 | 0 | |
| `firmware/andes_firmware.ksy` | 2 | 9 | 0 | |
| `firmware/broadcom_trx.ksy` | 9 | 32 | 1 | `expr/element read again inside itself` |
| `firmware/dfu.ksy` | 6 | 34 | 0 | |
| `firmware/ines.ksy` | 8 | 35 | 0 | |
| `firmware/uf2.ksy` | | | | `expr/bytes: first`, `expr/bytes: last` |
| `firmware/uimage.ksy` | 5 | 24 | 0 | |
| `font/grub2_font.ksy` | 15 | 28 | 0 | |
| `font/pcf_font.ksy` | 12 | 53 | 3 | `expr/field that is not read yet` |
| `font/ttf.ksy` | 4 | 14 | 1 | `expr/array: max` |
| `game/allegro_dat.ksy` | 11 | 41 | 0 | |
| `game/doom_wad.ksy` | 20 | 77 | 0 | |
| `game/dune_2_pak.ksy` | 4 | 6 | 1 | `expr/field that is not read yet`, `type/more than 16 values kept` |
| `game/fallout2_dat.ksy` | 6 | 15 | 1 | `process/zlib` |
| `game/fallout_dat.ksy` | 5 | 22 | 0 | |
| `game/ftl_dat.ksy` | 4 | 9 | 0 | |
| `game/gran_turismo_vol.ksy` | 3 | 13 | 0 | |
| `game/heaps_pak.ksy` | 6 | 19 | 1 | `expr/field that is not read yet` |
| `game/heroes_of_might_and_magic_agg.ksy` | 4 | 11 | 0 | |
| `game/heroes_of_might_and_magic_bmp.ksy` | 1 | 4 | 0 | |
| `game/minecraft_nbt.ksy` | 9 | 34 | 0 | |
| `game/quake2_md2.ksy` | 11 | 53 | 0 | |
| `game/quake_mdl.ksy` | 9 | 55 | 0 | |
| `game/quake_pak.ksy` | 4 | 10 | 0 | |
| `game/renderware_binary_stream.ksy` | 19 | 76 | 0 | |
| `game/saints_row_2_vpp_pc.ksy` | 5 | 29 | 0 | |
| `game/warcraft_2_pud.ksy` | 10 | 24 | 0 | |
| `geospatial/shapefile_index.ksy` | 5 | 21 | 0 | |
| `geospatial/shapefile_main.ksy` | 21 | 132 | 0 | |
| `hardware/dtb.ksy` | 9 | 30 | 0 | |
| `hardware/edid.ksy` | 4 | 55 | 0 | |
| `hardware/mifare/mifare_classic.ksy` | 11 | 32 | 4 | `expr/a structure as a value`, `expr/division handed to another structure`, `type/more than 16 values kept` |
| `image/bmp.ksy` | 16 | 66 | 0 | |
| `image/dicom.ksy` | 5 | 33 | 0 | |
| `image/exif.ksy` | 7 | 22 | 2 | `instance/io that is not the stream of a structure` |
| `image/gif.ksy` | 14 | 45 | 0 | |
| `image/gimp_brush.ksy` | 3 | 10 | 0 | |
| `image/icc_4.ksy` | 10 | 49 | 1 | `expr/string: length` |
| `image/ico.ksy` | 3 | 14 | 0 | |
| `image/jpeg.ksy` | 15 | 60 | 2 | `instance/io that is not the stream of a structure` |
| `image/nitf.ksy` | | | | `expr/method: substring`, `expr/string: to_i` |
| `image/pcx.ksy` | 5 | 25 | 0 | |
| `image/pcx_dcx.ksy` | 7 | 30 | 0 | |
| `image/pif.ksy` | 5 | 18 | 0 | |
| `image/png.ksy` | | | | `expr/element of bytes`, `expr/method: substring`, `expr/method: to_s`, `expr/string: length`, `process/zlib` |
| `image/psx_tim.ksy` | 2 | 10 | 0 | |
| `image/tga.ksy` | 4 | 36 | 0 | |
| `image/webp.ksy` | 11 | 58 | 0 | |
| `image/wmf.ksy` | 13 | 43 | 0 | |
| `image/xwd.ksy` | 3 | 35 | 0 | |
| `log/aix_utmp.ksy` | 3 | 15 | 0 | |
| `log/glibc_utmp.ksy` | 3 | 15 | 0 | |
| `log/hashcat_restore.ksy` | 1 | 10 | 0 | |
| `log/mcap.ksy` | 30 | 111 | 4 | `expr/_sizeof of what has no fixed size` |
| `log/sudoers_ts.ksy` | 6 | 27 | 0 | |
| `log/systemd_journal.ksy` | 5 | 52 | 0 | |
| `log/windows_evt_log.ksy` | 6 | 45 | 0 | |
| `machine_code/code_6502.ksy` | 2 | 6 | 0 | |
| `macos/compressed_resource.ksy` | 6 | 17 | 0 | |
| `macos/ds_store.ksy` | 7 | 24 | 1 | `instance/with no position` |
| `macos/mac_os_resource_snd.ksy` | 9 | 45 | 0 | |
| `macos/resource_compression/dcmp_0.ksy` | 12 | 27 | 0 | |
| `macos/resource_compression/dcmp_1.ksy` | 9 | 14 | 0 | |
| `macos/resource_compression/dcmp_2.ksy` | | | | `expr/member of a parameter`, `type/parameters on the first type` |
| `macos/resource_compression/dcmp_variable_length_integer.ksy` | 1 | 3 | 0 | |
| `macos/resource_fork.ksy` | 13 | 54 | 1 | `instance/defined by itself` |
| `media/android_opengl_shaders_cache.ksy` | 5 | 19 | 0 | |
| `media/au.ksy` | 2 | 8 | 0 | |
| `media/avi.ksy` | 7 | 41 | 0 | |
| `media/blender_blend.ksy` | 6 | 39 | 0 | |
| `media/creative_voice_file.ksy` | 8 | 27 | 0 | |
| `media/genmidi_op2.ksy` | 4 | 21 | 0 | |
| `media/id3v1_1.ksy` | 3 | 8 | 0 | |
| `media/id3v2_3.ksy` | 12 | 39 | 0 | |
| `media/id3v2_4.ksy` | | | | `expr/field that is not read yet` |
| `media/magicavoxel_vox.ksy` | 9 | 39 | 0 | |
| `media/ogg.ksy` | 2 | 17 | 0 | |
| `media/quicktime_mov.ksy` | 9 | 48 | 0 | |
| `media/standard_midi_file.ksy` | 16 | 39 | 0 | |
| `media/stl.ksy` | 3 | 11 | 0 | |
| `media/tracker_modules/fasttracker_xm_module.ksy` | | | | `expr/a structure as a value`, `expr/member of a parameter` |
| `media/tracker_modules/s3m.ksy` | 13 | 72 | 0 | |
| `media/vp8_duck_ivf.ksy` | 3 | 16 | 0 | |
| `media/wav.ksy` | 21 | 84 | 0 | |
| `ml/gguf.ksy` | | | | `expr/division handed to another structure`, `expr/element of a list written out`, `type/more than 16 values kept`, `valid/on a structure` |
| `network/bitcoin_transaction.ksy` | 6 | 32 | 0 | |
| `network/dime_message.ksy` | 6 | 26 | 0 | |
| `network/dns_packet.ksy` | 15 | 51 | 0 | |
| `network/ethernet_frame.ksy` | 16 | 80 | 0 | |
| `network/hccap.ksy` | 3 | 12 | 0 | |
| `network/hccapx.ksy` | 2 | 18 | 0 | |
| `network/icmp_packet.ksy` | 4 | 13 | 0 | |
| `network/ipv4_packet.ksy` | 14 | 70 | 0 | |
| `network/ipv6_packet.ksy` | 14 | 70 | 0 | |
| `network/microsoft_network_monitor_v2.ksy` | 22 | 115 | 0 | |
| `network/packet_ppi.ksy` | 26 | 143 | 0 | |
| `network/pcap.ksy` | 29 | 169 | 0 | |
| `network/protocol_body.ksy` | | | | `type/parameters on the first type` |
| `network/rtcp_payload.ksy` | 13 | 54 | 2 | `instance/with no position` |
| `network/rtp_packet.ksy` | 3 | 15 | 0 | |
| `network/rtpdump.ksy` | 5 | 31 | 0 | |
| `network/some_ip/some_ip.ksy` | 25 | 95 | 0 | |
| `network/some_ip/some_ip_container.ksy` | 26 | 97 | 0 | |
| `network/some_ip/some_ip_sd.ksy` | 21 | 76 | 0 | |
| `network/some_ip/some_ip_sd_entries.ksy` | 5 | 19 | 0 | |
| `network/some_ip/some_ip_sd_options.ksy` | 14 | 47 | 0 | |
| `network/tcp_segment.ksy` | 2 | 20 | 0 | |
| `network/tls_client_hello.ksy` | 12 | 35 | 0 | |
| `network/udp_datagram.ksy` | 1 | 5 | 0 | |
| `network/websocket.ksy` | 4 | 17 | 0 | |
| `scientific/nt_mdt/nt_mdt.ksy` | 28 | 192 | 0 | |
| `scientific/nt_mdt/nt_mdt_pal.ksy` | 4 | 26 | 0 | |
| `scientific/spectroscopy/avantes_roh60.ksy` | | | | `expr/a float as a value` |
| `scientific/spectroscopy/specpr.ksy` | 10 | 55 | 0 | |
| `security/efivar_signature_list.ksy` | 4 | 21 | 0 | |
| `security/openpgp_message.ksy` | 32 | 85 | 0 | |
| `security/ssh_public_key.ksy` | 8 | 18 | 0 | |
| `serialization/asn1/asn1_der.ksy` | 6 | 13 | 0 | |
| `serialization/bson.ksy` | 14 | 42 | 0 | |
| `serialization/chrome_pak.ksy` | 4 | 15 | 1 | `expr/element read again inside itself` |
| `serialization/google_protobuf.ksy` | 5 | 12 | 0 | |
| `serialization/microsoft_cfb.ksy` | 5 | 41 | 0 | |
| `serialization/msgpack.ksy` | 2 | 25 | 0 | |
| `serialization/php_serialized_value.ksy` | | | | `expr/string: to_i` |
| `serialization/python_pickle.ksy` | 21 | 40 | 0 | |
| `serialization/ruby_marshal.ksy` | 11 | 32 | 0 | |
| `windows/regf.ksy` | 15 | 79 | 0 | |
| `windows/windows_lnk_file.ksy` | 17 | 74 | 0 | |
| `windows/windows_minidump.ksy` | 15 | 77 | 0 | |
| `windows/windows_resource_file.ksy` | 4 | 20 | 0 | |
| `windows/windows_shell_items.ksy` | 6 | 14 | 0 | |
| `windows/windows_systemtime.ksy` | 1 | 8 | 0 | |
