//! Incrusta en PunteroDidactico.exe el icono (punterodidactico_v2.ico), la
//! información de versión (VS_VERSIONINFO) y el manifiesto XML de Windows
//! generando un objeto COFF x86_64 con sección .rsrc en Rust puro, sin
//! depender de windres.exe ni Visual Studio.

use std::env;
use std::fs;
use std::path::PathBuf;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const RT_VERSION: u32 = 16;
const RT_MANIFEST: u32 = 24;

const LANG_NEUTRAL: u32 = 0x0000;
const LANG_ES: u32 = 0x0C0A;

const MANIFIESTO: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity
    version="4.0.0.0"
    processorArchitecture="amd64"
    name="SamuelZapataJurado.PunteroDidactico"
    type="win32"/>
  <description>Puntero láser, marcador, resaltador, figuras y lupa para dar clase</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir.join("..").join("punterodidactico_v2.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", ico_path.display());

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let ico = fs::read(&ico_path).expect("no se pudo leer punterodidactico_v2.ico");
    let (icons, group_icon) = parsear_ico(&ico);
    let version = construir_version_info();

    // (Tipo, ID, Idioma, datos) — ordenados ascendentemente por Tipo y luego ID.
    let mut entradas: Vec<(u32, u32, u32, Vec<u8>)> = Vec::new();
    for (idx, datos) in icons.into_iter().enumerate() {
        entradas.push((RT_ICON, (idx + 1) as u32, LANG_NEUTRAL, datos));
    }
    entradas.push((RT_GROUP_ICON, 1, LANG_NEUTRAL, group_icon));
    entradas.push((RT_VERSION, 1, LANG_ES, version));
    entradas.push((RT_MANIFEST, 1, LANG_NEUTRAL, MANIFIESTO.as_bytes().to_vec()));

    let coff = construir_coff_rsrc(&entradas);
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let obj_path = out_dir.join("recursos.o");
    fs::write(&obj_path, coff).expect("no se pudo escribir recursos.o");

    // Enlaza los recursos solo en el ejecutable principal (no en los binarios de test).
    println!("cargo:rustc-link-arg-bin=PunteroDidactico={}", obj_path.display());
}

fn u16_le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn parsear_ico(ico: &[u8]) -> (Vec<Vec<u8>>, Vec<u8>) {
    assert!(ico.len() >= 6, "archivo .ico demasiado pequeño");
    let count = u16_le(ico, 4) as usize;
    assert!(ico.len() >= 6 + count * 16, "cabecera .ico incompleta");

    let mut group = Vec::with_capacity(6 + count * 14);
    group.extend_from_slice(&0u16.to_le_bytes()); // reserved
    group.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    group.extend_from_slice(&(count as u16).to_le_bytes());

    let mut icons = Vec::with_capacity(count);
    for i in 0..count {
        let base = 6 + i * 16;
        let w = ico[base];
        let h = ico[base + 1];
        let colors = ico[base + 2];
        let reserved = ico[base + 3];
        let mut planes = u16_le(ico, base + 4);
        if planes == 0 {
            planes = 1;
        }
        let bpp = u16_le(ico, base + 6);
        let size = u32_le(ico, base + 8) as usize;
        let offset = u32_le(ico, base + 12) as usize;
        assert!(offset + size <= ico.len(), "entrada .ico fuera de rango");
        icons.push(ico[offset..offset + size].to_vec());

        // GRPICONDIRENTRY (14 bytes)
        group.push(w);
        group.push(h);
        group.push(colors);
        group.push(reserved);
        group.extend_from_slice(&planes.to_le_bytes());
        group.extend_from_slice(&bpp.to_le_bytes());
        group.extend_from_slice(&(size as u32).to_le_bytes());
        group.extend_from_slice(&((i + 1) as u16).to_le_bytes()); // nID
    }
    (icons, group)
}

fn utf16_z(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity((s.len() + 1) * 2);
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn alinear4(buf: &mut Vec<u8>) {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

fn bloque_version(key: &str, value_type: u16, value_len_field: u16, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&0u16.to_le_bytes()); // wLength (se rellena al final)
    b.extend_from_slice(&value_len_field.to_le_bytes());
    b.extend_from_slice(&value_type.to_le_bytes());
    b.extend_from_slice(&utf16_z(key));
    alinear4(&mut b);
    if !value.is_empty() {
        b.extend_from_slice(value);
    }
    for (idx, child) in children.iter().enumerate() {
        alinear4(&mut b);
        b.extend_from_slice(child);
        let _ = idx;
    }
    let len = b.len() as u16;
    b[0..2].copy_from_slice(&len.to_le_bytes());
    b
}

fn construir_version_info() -> Vec<u8> {
    let pares = [
        ("CompanyName", "Samuel Zapata Jurado"),
        ("FileDescription", "Puntero láser, marcador, resaltador y lupa para dar clase"),
        ("FileVersion", "4.0.0.0"),
        ("InternalName", "PunteroDidactico"),
        ("LegalCopyright", "Copyright (c) 2026 Samuel Zapata Jurado (MIT)"),
        ("OriginalFilename", "PunteroDidactico.exe"),
        ("ProductName", "PunteroDidactico"),
        ("ProductVersion", "4.0.0"),
    ];

    let mut cadenas = Vec::new();
    for (k, v) in pares {
        let val = utf16_z(v);
        let palabras = (val.len() / 2) as u16;
        cadenas.push(bloque_version(k, 1, palabras, &val, &[]));
    }
    // 0C0A = Español (Internacional), 04B0 = Unicode (1200)
    let string_table = bloque_version("0c0a04b0", 1, 0, &[], &cadenas);
    let string_file_info = bloque_version("StringFileInfo", 1, 0, &[], &[string_table]);

    let mut trans = Vec::with_capacity(4);
    trans.extend_from_slice(&(LANG_ES as u16).to_le_bytes());
    trans.extend_from_slice(&0x04B0u16.to_le_bytes());
    let var_trans = bloque_version("Translation", 0, 4, &trans, &[]);
    let var_file_info = bloque_version("VarFileInfo", 1, 0, &[], &[var_trans]);

    // VS_FIXEDFILEINFO (52 bytes)
    let mut ffi = Vec::with_capacity(52);
    ffi.extend_from_slice(&0xFEEF_04BDu32.to_le_bytes()); // dwSignature
    ffi.extend_from_slice(&0x0001_0000u32.to_le_bytes()); // dwStrucVersion
    ffi.extend_from_slice(&((4u32 << 16) | 0u32).to_le_bytes()); // dwFileVersionMS (4.0)
    ffi.extend_from_slice(&((0u32 << 16) | 0u32).to_le_bytes()); // dwFileVersionLS (0.0)
    ffi.extend_from_slice(&((4u32 << 16) | 0u32).to_le_bytes()); // dwProductVersionMS (4.0)
    ffi.extend_from_slice(&((0u32 << 16) | 0u32).to_le_bytes()); // dwProductVersionLS (0.0)
    ffi.extend_from_slice(&0x0000_003Fu32.to_le_bytes()); // dwFileFlagsMask
    ffi.extend_from_slice(&0x0000_0000u32.to_le_bytes()); // dwFileFlags
    ffi.extend_from_slice(&0x0004_0004u32.to_le_bytes()); // dwFileOS = VOS_NT_WINDOWS32
    ffi.extend_from_slice(&0x0000_0001u32.to_le_bytes()); // dwFileType = VFT_APP
    ffi.extend_from_slice(&0x0000_0000u32.to_le_bytes()); // dwFileSubtype
    ffi.extend_from_slice(&0x0000_0000u32.to_le_bytes()); // dwFileDateMS
    ffi.extend_from_slice(&0x0000_0000u32.to_le_bytes()); // dwFileDateLS

    bloque_version("VS_VERSION_INFO", 0, 52, &ffi, &[string_file_info, var_file_info])
}

/// Construye un archivo objeto PE/COFF x86_64 con una sola sección `.rsrc`.
fn construir_coff_rsrc(entradas: &[(u32, u32, u32, Vec<u8>)]) -> Vec<u8> {
    // Agrupar por tipo -> lista de (id, lang, datos)
    let mut tipos: Vec<(u32, Vec<(u32, u32, &[u8])>)> = Vec::new();
    for (t, id, lang, datos) in entradas {
        if let Some(pos) = tipos.iter().position(|(k, _)| k == t) {
            tipos[pos].1.push((*id, *lang, datos.as_slice()));
        } else {
            tipos.push((*t, vec![(*id, *lang, datos.as_slice())]));
        }
    }
    tipos.sort_by_key(|(t, _)| *t);
    for (_, items) in &mut tipos {
        items.sort_by_key(|(id, lang, _)| (*id, *lang));
    }

    let n_tipos = tipos.len();
    let n_items: usize = tipos.iter().map(|(_, v)| v.len()).sum();

    // Calcular tamaños de los directorios para conocer los desplazamientos exactos:
    // Nivel 1: 16 + 8 * n_tipos
    let l1_size = 16 + 8 * n_tipos;
    // Nivel 2: un directorio por tipo (16 + 8 * items.len())
    let mut l2_offsets = Vec::with_capacity(n_tipos);
    let mut off = l1_size;
    for (_, items) in &tipos {
        l2_offsets.push(off);
        off += 16 + 8 * items.len();
    }
    // Nivel 3: un directorio por entrada (16 + 8 * 1 = 24 bytes cada uno)
    let l3_start = off;
    off += n_items * 24;
    // Entradas IMAGE_RESOURCE_DATA_ENTRY (16 bytes cada una)
    let data_entries_start = off;
    off += n_items * 16;
    // Alinear datos a 4 bytes
    let data_start = (off + 3) & !3;

    let mut rsrc = Vec::new();
    let mut relocs: Vec<u32> = Vec::with_capacity(n_items);

    let escribir_dir = |buf: &mut Vec<u8>, n_id: u16| {
        buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
        buf.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
        buf.extend_from_slice(&0u16.to_le_bytes()); // MajorVersion
        buf.extend_from_slice(&0u16.to_le_bytes()); // MinorVersion
        buf.extend_from_slice(&0u16.to_le_bytes()); // NumberOfNamedEntries
        buf.extend_from_slice(&n_id.to_le_bytes()); // NumberOfIdEntries
    };

    // Nivel 1 (raíz)
    escribir_dir(&mut rsrc, n_tipos as u16);
    for (i, (tipo, _)) in tipos.iter().enumerate() {
        rsrc.extend_from_slice(&tipo.to_le_bytes());
        rsrc.extend_from_slice(&((l2_offsets[i] as u32) | 0x8000_0000).to_le_bytes());
    }

    // Nivel 2 (por ID de recurso)
    let mut idx_global = 0usize;
    for (_, items) in &tipos {
        escribir_dir(&mut rsrc, items.len() as u16);
        for (id, _, _) in items {
            let l3_off = l3_start + idx_global * 24;
            rsrc.extend_from_slice(&id.to_le_bytes());
            rsrc.extend_from_slice(&((l3_off as u32) | 0x8000_0000).to_le_bytes());
            idx_global += 1;
        }
    }

    // Nivel 3 (por idioma)
    idx_global = 0;
    for (_, items) in &tipos {
        for (_, lang, _) in items {
            escribir_dir(&mut rsrc, 1);
            let de_off = data_entries_start + idx_global * 16;
            rsrc.extend_from_slice(&lang.to_le_bytes());
            rsrc.extend_from_slice(&(de_off as u32).to_le_bytes());
            idx_global += 1;
        }
    }

    // Tabla de IMAGE_RESOURCE_DATA_ENTRY + bloque de cargas útiles
    let mut payloads = Vec::new();
    for (_, items) in &tipos {
        for (_, _, datos) in items {
            while payloads.len() % 4 != 0 {
                payloads.push(0);
            }
            let data_rva_in_rsrc = (data_start + payloads.len()) as u32;
            let reloc_pos = rsrc.len() as u32;
            relocs.push(reloc_pos);
            rsrc.extend_from_slice(&data_rva_in_rsrc.to_le_bytes()); // OffsetToData
            rsrc.extend_from_slice(&(datos.len() as u32).to_le_bytes()); // Size
            rsrc.extend_from_slice(&0u32.to_le_bytes()); // CodePage
            rsrc.extend_from_slice(&0u32.to_le_bytes()); // Reserved
            payloads.extend_from_slice(datos);
        }
    }
    while rsrc.len() < data_start {
        rsrc.push(0);
    }
    rsrc.extend_from_slice(&payloads);
    while rsrc.len() % 4 != 0 {
        rsrc.push(0);
    }

    // Ensamblar objeto COFF x86_64
    let raw_ptr = 20u32 + 40u32;
    let reloc_ptr = raw_ptr + rsrc.len() as u32;
    let sym_ptr = reloc_ptr + (relocs.len() as u32) * 10;

    let mut coff = Vec::with_capacity(sym_ptr as usize + 18 + 4);
    // IMAGE_FILE_HEADER (20 bytes)
    coff.extend_from_slice(&0x8664u16.to_le_bytes()); // Machine = AMD64
    coff.extend_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    coff.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    coff.extend_from_slice(&sym_ptr.to_le_bytes()); // PointerToSymbolTable
    coff.extend_from_slice(&1u32.to_le_bytes()); // NumberOfSymbols
    coff.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    coff.extend_from_slice(&0u16.to_le_bytes()); // Characteristics

    // IMAGE_SECTION_HEADER (40 bytes)
    coff.extend_from_slice(b".rsrc\0\0\0");
    coff.extend_from_slice(&0u32.to_le_bytes()); // VirtualSize
    coff.extend_from_slice(&0u32.to_le_bytes()); // VirtualAddress
    coff.extend_from_slice(&(rsrc.len() as u32).to_le_bytes()); // SizeOfRawData
    coff.extend_from_slice(&raw_ptr.to_le_bytes()); // PointerToRawData
    coff.extend_from_slice(&reloc_ptr.to_le_bytes()); // PointerToRelocations
    coff.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    coff.extend_from_slice(&(relocs.len() as u16).to_le_bytes()); // NumberOfRelocations
    coff.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    // IMAGE_SCN_CNT_INITIALIZED_DATA | IMAGE_SCN_MEM_READ | IMAGE_SCN_ALIGN_4BYTES
    coff.extend_from_slice(&0x4030_0040u32.to_le_bytes());

    // Raw .rsrc data
    coff.extend_from_slice(&rsrc);

    // Relocations (IMAGE_REL_AMD64_ADDR32NB = 0x0003)
    for pos in relocs {
        coff.extend_from_slice(&pos.to_le_bytes());
        coff.extend_from_slice(&0u32.to_le_bytes()); // SymbolTableIndex = 0 (.rsrc)
        coff.extend_from_slice(&0x0003u16.to_le_bytes());
    }

    // Symbol Table: 1 static symbol ".rsrc" (18 bytes)
    coff.extend_from_slice(b".rsrc\0\0\0");
    coff.extend_from_slice(&0u32.to_le_bytes()); // Value
    coff.extend_from_slice(&1i16.to_le_bytes()); // SectionNumber (1-based)
    coff.extend_from_slice(&0u16.to_le_bytes()); // Type
    coff.push(3); // StorageClass = IMAGE_SYM_CLASS_STATIC
    coff.push(0); // NumberOfAuxSymbols

    // Empty String Table (4 bytes)
    coff.extend_from_slice(&4u32.to_le_bytes());
    coff
}
