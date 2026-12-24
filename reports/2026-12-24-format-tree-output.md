# The graph of the known formats

Source: https://github.com/kaitai-io/kaitai_struct_formats
Revision: `8654656f8d7e1248714618d9c174d7a2d7f4d1c9`

| | Count |
|---|---:|
| Formats | 253 |
| of Kaitai's gallery | 194 |
| described in `formats/` | 35 |
| of the model | 3 |
| another format with something more | 21 |
| Ancestors in common, computed | 71 |
| Arrows | 371 |
| proven, and the proof taken again by the kernel | 350 |
| by definition | 21 |
| Entries with several parents | 41 |
| Forms computed | 259 |
| Formats whose form is known to be all of them | 27 |
| Formats that refuse no file but one that is too short, or for a reason that is not followed | 40 |
| Fixed bytes, not zero, that two formats must share | 3 |

## Ancestors in common

Most formats first. `·a` is a number of bytes that each format sets, `…` any number of them. `#0:u4 be` is a number of four bytes, the highest first, `#0:ub order c` one whose size and order each format sets, and `[#0]` as many bytes. `@#0` goes to the byte of that number, `@end-8` to eight before the end, and `&` starts again from the first byte.

| | Formats | Under | Structure |
|---|---:|---|---|
| 41 | 46 | 0 | `·a #0:ub order c ·d [#0+e]{}` |
| 42 | 16 | 0 | `·a #0:ub order c ·d (·e) × #0` |
| 43 | 11 | 0 | `·a (·b #0:uc order d ·e [#0+f]{} …) × to the end` |
| 44 | 7 | 0 | `·a #0:ub order c ·d #1:ue order c @#0+f ·g [#1+h]{}` |
| 45 | 6 | 0 | `·a #0:ub ·c (·d #1:ue ·f [#1+g]{} …) × #0` |
| 46 | 5 | 0 | `·a (·b) × to the end` |
| 47 | 4 | 0 | `·a #0:u4 le ·b #1:u4 le @#1 ·c (·d) × #0` |
| 48 | 2 | 0 | `("MZ" \| "ZM")` |
| 50 | 2 | 0 | `"\n"` |
| 52 | 2 | 0 | `"ID3"` |
| 54 | 14 | 0 | only 227 of the 256 bytes |
| 56 | 2 | 0 | `"BOOTLDR!"` |
| 57 | 2 | 0 | `"\xca\xfe\xba\xbe"` |
| 58 | 2 | 0 | `"IDP"` |
| 59 | 2 | 0 | `"PACK"` |
| 60 | 2 | 0 | `"wOF"` |
| 146 | 35 | 41 | `·a #0:u4 order b ·c [#0+d]{}` |
| 147 | 29 | 41 | `·a #0:ub le ·c [#0+d]{}` |
| 148 | 19 | 41 | `·a #0:ub be ·c [#0+d]{}` |
| 149 | 10 | 42 | `·a #0:u4 order b ·c (·d) × #0` |
| 150 | 10 | 41 | `·a #0:ub order c ·d [#0+e]{·f (·g #1:uh order c ·i [#1+j]{} …) × to the end}` |
| 151 | 9 | 43 | `·a (·b #0:uc le ·d [#0+e]{} …) × to the end` |
| 152 | 8 | 42 | `·a #0:ub le ·c (·d) × #0` |
| 153 | 8 | 42 | `·a #0:ub be ·c (·d) × #0` |
| 154 | 7 | 41 | `·a #0:u2 order b ·c [#0+d]{}` |
| 155 | 6 | 43 | `·a (·b #0:u4 order c ·d [#0+e]{} …) × to the end` |
| 156 | 6 | 42 | `·a #0:u2 order b ·c (·d) × #0` |
| 157 | 6 | 44 | `·a #0:ub order c ·d #1:ue order c @#0 ·f [#1+g]{}` |
| 158 | 6 | 44 | `·a #0:u4 order b ·c #1:u4 order b @#0+d ·e [#1+f]{}` |
| 159 | 5 | 45 | `·a #0:ub order c ·d (·e #1:uf order c ·g [#1+h]{} …) × #0` |
| 160 | 3 | 43 | `·a (·b #0:u2 order c ·d [#0+e]{} …) × to the end` |
| 161 | 3 | 45 | `·a #0:ub order c ·d (·e #1:uf le ·g [#1+h]{} …) × #0` |
| 162 | 3 | 43 | `·a (·b #0:uc be ·d [#0+e]{} …) × to the end` |
| 180 | 4 | 159 | `·a #0:ub be ·c (·d #1:ue be ·f [#1+g]{} …) × #0` |
| 181 | 4 | 157 | `·a #0:ub le ·c #1:ud le @#0 ·e [#1+f]{}` |
| 182 | 5 | 146 | `·a #0:u4 order b ·c [#0+d]{·e (·f) × to the end}` |
| 183 | 3 | 159 | `·a #0:u4 order b ·c (·d #1:ue order b ·f [#1+g]{} …) × #0` |
| 184 | 3 | 159 | `·a #0:ub order c ·d (·e #1:u4 order c ·f [#1+g]{} …) × #0` |
| 185 | 3 | 158 | `·a #0:u4 be ·b #1:u4 be @#0+c ·d [#1+e]{}` |
| 186 | 2 | 147 | `·a #0:ub le ·c [#0+d]{·e #1:uf le ·g #2:u4 le} ·h (·i [#1+j]{} …) × #2` |
| 187 | 2 | 147 | `·a #0:u8 le ·b [#0+c]{}` |
| 188 | 2 | 161 | `·a #0:u4 order b ·c (·d #1:ue le ·f [#1+g]{} …) × #0` |
| 191 | 20 | 146, 147 | `·a #0:u4 le ·b [#0+c]{}` |
| 192 | 15 | 146, 148 | `·a #0:u4 be ·b [#0+c]{}` |
| 193 | 9 | 146, 150 | `·a #0:u4 order b ·c [#0+d]{·e (·f #1:u4 order b ·g [#1+h]{} …) × to the end}` |
| 194 | 7 | 147, 150 | `·a #0:ub le ·c [#0+d]{·e (·f #1:ug le ·h [#1+i]{} …) × to the end}` |
| 195 | 5 | 151, 155 | `·a (·b #0:u4 le ·c [#0+d]{} …) × to the end` |
| 196 | 5 | 147, 154 | `·a #0:u2 le ·b [#0+c]{}` |
| 197 | 5 | 149, 152 | `·a #0:u4 le ·b (·c) × #0` |
| 198 | 5 | 149, 153 | `·a #0:u4 be ·b (·c) × #0` |
| 199 | 5 | 157, 158 | `·a #0:u4 order b ·c #1:u4 order b @#0 ·d [#1+e]{}` |
| 200 | 3 | 153, 156 | `·a #0:u2 be ·b (·c) × #0` |
| 201 | 3 | 152, 156 | `·a #0:u2 le ·b (·c) × #0` |
| 202 | 2 | 151, 160 | `·a (·b #0:u2 le ·c [#0+d]{} …) × to the end` |
| 203 | 2 | 180 | `·a #0:ub be ·c (·d #1:ue be ·f [#1+g]{} …) × #0 ·h #2:ui be ·j (·k #3:ul be ·m [#3+n]{} …) × #2` |
| 204 | 2 | 148, 154 | `·a #0:u2 be ·b [#0+c]{}` |
| 205 | 2 | 147, 148 | `·a #0:u1 ·b [#0+c]{}` |
| 206 | 2 | 159, 161 | `·a #0:ub le ·c (·d #1:ue le ·f [#1+g]{} …) × #0` |
| 214 | 8 | 191 | `·4 #0:u4 le [#0]{}` |
| 217 | 5 | 192 | `·4 #0:u4 be [#0]{}` |
| 219 | 2 | 180, 183 | `·a #0:u4 be ·b (·c #1:ud be ·e [#1+f]{} …) × #0` |
| 220 | 2 | 180, 184 | `·a #0:ub be ·c (·d #1:u4 be ·e [#1+f]{} …) × #0` |
| 221 | 2 | 183, 184 | `·a #0:u4 order b ·c (·d #1:u4 order b ·e [#1+f]{} …) × #0` |
| 222 | 2 | 161, 180 | `·a #0:ub be ·c (·d #1:u1 ·e [#1+f]{} …) × #0` |
| 223 | 2 | 191 | `·a #0:u4 le ·b [#0+c]{·d #1:ue le ·f [#1+g]{}}` |
| 264 | 3 | 181, 199 | `·a #0:u4 le ·b #1:u4 le @#0 ·c [#1+d]{}` |
| 265 | 4 | 182, 192 | `·a #0:u4 be "ftyp" ·b [#0+c]{·d (·e) × to the end}` |
| 266 | 2 | 185, 199 | `·a #0:u4 be ·b #1:u4 be @#0 ·c [#1+d]{}` |
| 279 | 2 | 264 | `·a #0:u4 le ·b #1:u4 le @#0 ·c [#1+d]{·e (·f) × to the end}` |
| 284 | 3 | 193, 217 | `"FORM" #0:u4 be [#0]{·4 (·4 #1:u4 be [#1]{} …) × to the end}` |
| 291 | 6 | 193, 194, 214 | `"RIFF" #0:u4 le [#0]{·4 (·4 #1:u4 le [#1]{} …) × to the end}` |

## Formats

| Format | Right under |
|---|---|
| `3d/gltf_binary` | 195 |
| `archive/android_bootldr_asus` | 56 |
| `archive/android_bootldr_huawei` | 196 |
| `archive/android_bootldr_qcom` | 56, 197 |
| `archive/android_dto` | 198 |
| `archive/android_img` | any file |
| `archive/android_sparse` | 186, 196 |
| `archive/cpio_old_le` | 202 |
| `archive/gzip` | any file |
| `archive/lzh` | any file |
| `archive/mozilla_mar` | 203, 219, 220, 221 |
| `archive/nix_nar` | 187 |
| `archive/phar_without_stub` | 191 |
| `archive/rar` | any file |
| `archive/respack` | 191 |
| `archive/rpm` | 198 |
| `archive/xar` | 204 |
| `archive/zchunk` | any file |
| `archive/zip` | any file |
| `archive/zisofs` | any file |
| `cad/monomakh_sapr_chg` | 151 |
| `common/bcd` | any file |
| `common/bytes_with_io` | any file |
| `common/dos_datetime` | any file |
| `common/riff` | 214 |
| `common/utf16_with_bom` | any file |
| `common/utf8_string` | any file |
| `common/vlq_base128_be` | any file |
| `common/vlq_base128_le` | any file |
| `database/dbf` | any file |
| `database/gettext_mo` | any file |
| `database/sqlite3` | any file |
| `database/tsm` | any file |
| `executable/android_nanoapp_header` | any file |
| `executable/dex` | 47 |
| `executable/dos_mz` | 48 |
| `executable/elf` | any file |
| `executable/java_class` | 57 |
| `executable/mach_o` | any file |
| `executable/mach_o_fat` | 57, 198 |
| `executable/microsoft_pe` | 48 |
| `executable/python_pyc_27` | any file |
| `executable/swf` | any file |
| `executable/uefi_te` | any file |
| `filesystem/amlogic_emmc_partitions` | 197 |
| `filesystem/android_super` | any file |
| `filesystem/apm_partition_table` | any file |
| `filesystem/apple_single_double` | 200 |
| `filesystem/btrfs_stream` | 195 |
| `filesystem/cramfs` | any file |
| `filesystem/ext2` | any file |
| `filesystem/gpt_partition_table` | any file |
| `filesystem/iso9660` | any file |
| `filesystem/luks` | any file |
| `filesystem/lvm2` | any file |
| `filesystem/mbr_partition_table` | any file |
| `filesystem/tplink_minifs` | any file |
| `filesystem/tr_dos_image` | any file |
| `filesystem/ubifs` | 186, 191 |
| `filesystem/vdi` | any file |
| `filesystem/vfat` | any file |
| `filesystem/vmware_vmdk` | any file |
| `filesystem/zx_spectrum_tap` | any file |
| `firmware/andes_firmware` | any file |
| `firmware/broadcom_trx` | any file |
| `firmware/dfu` | any file |
| `firmware/ines` | any file |
| `firmware/uf2` | any file |
| `firmware/uimage` | 192 |
| `font/grub2_font` | any file |
| `font/pcf_font` | 197 |
| `font/ttf` | 200 |
| `formats/aiff` | 284 |
| `formats/ani_cursor` | 291 |
| `formats/arrow_file` | any file |
| `formats/avif` | `formats/iso_media` |
| `formats/avro` | any file |
| `formats/bzip2` | any file |
| `formats/ebml` | any file |
| `formats/flac` | any file |
| `formats/git_index` | any file |
| `formats/git_pack` | 59 |
| `formats/hdf5` | any file |
| `formats/heic` | `formats/iso_media` |
| `formats/iff_form` | 284 |
| `formats/ilbm` | 284 |
| `formats/iso_media` | 265 |
| `formats/lz4_frame` | any file |
| `formats/m4a` | `formats/iso_media` |
| `formats/npy` | 196 |
| `formats/orc` | any file |
| `formats/parquet` | any file |
| `formats/pcapng` | 50, 191 |
| `formats/pdf` | any file |
| `formats/redis_rdb` | any file |
| `formats/riff_file` | 291 |
| `formats/safetensors` | 187 |
| `formats/seven_zip` | any file |
| `formats/soundfont2` | 291 |
| `formats/tar_ustar` | any file |
| `formats/tzif` | any file |
| `formats/wasm` | any file |
| `formats/wave` | 291 |
| `formats/woff` | 60, 200 |
| `formats/woff2` | 60 |
| `formats/xz` | any file |
| `formats/zstd_frame` | any file |
| `game/allegro_dat` | any file |
| `game/doom_wad` | 47 |
| `game/dune_2_pak` | any file |
| `game/fallout2_dat` | any file |
| `game/fallout_dat` | 188, 219, 222 |
| `game/ftl_dat` | 197 |
| `game/gran_turismo_vol` | 201 |
| `game/heaps_pak` | 223 |
| `game/heroes_of_might_and_magic_agg` | 201 |
| `game/heroes_of_might_and_magic_bmp` | any file |
| `game/minecraft_nbt` | 50 |
| `game/quake2_md2` | 47, 58 |
| `game/quake_mdl` | 58 |
| `game/quake_pak` | 59, 279 |
| `game/renderware_binary_stream` | 191 |
| `game/saints_row_2_vpp_pc` | 182, 191 |
| `game/warcraft_2_pud` | 195 |
| `geospatial/shapefile_index` | any file |
| `geospatial/shapefile_main` | any file |
| `hardware/dtb` | 266 |
| `hardware/edid` | any file |
| `hardware/mifare/mifare_classic` | any file |
| `image/bmp` | 223 |
| `image/dicom` | any file |
| `image/exif` | any file |
| `image/gif` | any file |
| `image/gimp_brush` | 192 |
| `image/icc_4` | 198 |
| `image/ico` | 201 |
| `image/jpeg` | any file |
| `image/nitf` | any file |
| `image/pcx` | any file |
| `image/pcx_dcx` | any file |
| `image/pif` | 264 |
| `image/png` | 192 |
| `image/psx_tim` | 191 |
| `image/tga` | 205 |
| `image/webp` | 291 |
| `image/wmf` | any file |
| `image/xwd` | 192 |
| `json` | 54 |
| `json/cyclonedx` | `json` |
| `json/geojson` | `json` |
| `json/geojson_feature` | `json/geojson` |
| `json/geojson_feature_collection` | `json/geojson` |
| `json/gltf` | `json` |
| `json/har` | `json` |
| `json/ipynb` | `json` |
| `json/openapi` | `json` |
| `json/sarif` | `json` |
| `json/source_map` | `json` |
| `json/stac_item` | `json/geojson_feature` |
| `json/topojson` | `json` |
| `lines` | 54 |
| `log/aix_utmp` | 46 |
| `log/glibc_utmp` | 46 |
| `log/hashcat_restore` | any file |
| `log/mcap` | any file |
| `log/sudoers_ts` | 202 |
| `log/systemd_journal` | 181 |
| `log/windows_evt_log` | 195 |
| `machine_code/code_6502` | any file |
| `macos/compressed_resource` | any file |
| `macos/ds_store` | 185 |
| `macos/mac_os_resource_snd` | any file |
| `macos/resource_compression/dcmp_0` | any file |
| `macos/resource_compression/dcmp_1` | any file |
| `macos/resource_compression/dcmp_2` | any file |
| `macos/resource_compression/dcmp_variable_length_integer` | any file |
| `macos/resource_fork` | 266 |
| `media/android_opengl_shaders_cache` | any file |
| `media/au` | 192 |
| `media/avi` | 291 |
| `media/blender_blend` | any file |
| `media/creative_voice_file` | any file |
| `media/genmidi_op2` | any file |
| `media/id3v1_1` | any file |
| `media/id3v2_3` | 52 |
| `media/id3v2_4` | 52 |
| `media/magicavoxel_vox` | any file |
| `media/ogg` | any file |
| `media/quicktime_mov` | any file |
| `media/standard_midi_file` | 220 |
| `media/stl` | 197 |
| `media/tracker_modules/fasttracker_xm_module` | 191 |
| `media/tracker_modules/s3m` | 196 |
| `media/vp8_duck_ivf` | 188, 206, 221 |
| `media/wav` | 214 |
| `ml/gguf` | 45 |
| `network/bitcoin_transaction` | 203, 206, 222 |
| `network/dime_message` | 160, 162 |
| `network/dns_packet` | any file |
| `network/ethernet_frame` | any file |
| `network/hccap` | 46 |
| `network/hccapx` | 151, 162 |
| `network/icmp_packet` | any file |
| `network/ipv4_packet` | any file |
| `network/ipv6_packet` | any file |
| `network/microsoft_network_monitor_v2` | 279 |
| `network/packet_ppi` | 194, 196 |
| `network/pcap` | any file |
| `network/protocol_body` | any file |
| `network/rtcp_payload` | any file |
| `network/rtp_packet` | any file |
| `network/rtpdump` | any file |
| `network/some_ip/some_ip` | 217 |
| `network/some_ip/some_ip_container` | 155, 162 |
| `network/some_ip/some_ip_sd` | 217 |
| `network/some_ip/some_ip_sd_entries` | any file |
| `network/some_ip/some_ip_sd_options` | any file |
| `network/tcp_segment` | any file |
| `network/tls_client_hello` | 205 |
| `network/udp_datagram` | 204 |
| `network/websocket` | any file |
| `scientific/nt_mdt/nt_mdt` | 191 |
| `scientific/nt_mdt/nt_mdt_pal` | 198 |
| `scientific/spectroscopy/avantes_roh60` | any file |
| `scientific/spectroscopy/specpr` | 46 |
| `security/efivar_signature_list` | 195 |
| `security/openpgp_message` | any file |
| `security/ssh_public_key` | 192 |
| `serialization/asn1/asn1_der` | any file |
| `serialization/bson` | 191 |
| `serialization/chrome_pak` | any file |
| `serialization/google_protobuf` | any file |
| `serialization/microsoft_cfb` | any file |
| `serialization/msgpack` | any file |
| `serialization/php_serialized_value` | any file |
| `serialization/python_pickle` | any file |
| `serialization/ruby_marshal` | any file |
| `sqlite/geopackage` | `database/sqlite3` |
| `windows/regf` | 46 |
| `windows/windows_lnk_file` | any file |
| `windows/windows_minidump` | 47 |
| `windows/windows_resource_file` | any file |
| `windows/windows_shell_items` | any file |
| `windows/windows_systemtime` | any file |
| `yaml` | any file |
| `zip/apk` | `archive/zip` |
| `zip/docx` | `zip/opc` |
| `zip/epub` | `archive/zip` |
| `zip/jar` | `archive/zip` |
| `zip/odf` | `archive/zip` |
| `zip/opc` | `archive/zip` |
| `zip/pptx` | `zip/opc` |
| `zip/xlsx` | `zip/opc` |
