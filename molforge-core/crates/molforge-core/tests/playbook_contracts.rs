use molforge_core::engines::{
    multiwfn_menu_commands, parse_multiwfn_banner_version, MultiwfnVersion,
};
use molforge_core::io::{check_file_size_limit, decode_text_bytes, probe_fchk_header};

#[test]
fn test_decode_text_bytes_utf16_utf8_gbk() {
    // UTF-16LE BOM
    let mut u16le = vec![0xFF, 0xFE];
    for cu in "ORCA计算输出".encode_utf16() {
        u16le.extend_from_slice(&cu.to_le_bytes());
    }
    assert_eq!(decode_text_bytes(&u16le), "ORCA计算输出");

    // UTF-16BE BOM
    let mut u16be = vec![0xFE, 0xFF];
    for cu in "Gaussian日志".encode_utf16() {
        u16be.extend_from_slice(&cu.to_be_bytes());
    }
    assert_eq!(decode_text_bytes(&u16be), "Gaussian日志");

    // UTF-8 BOM
    let mut u8bom = vec![0xEF, 0xBB, 0xBF];
    u8bom.extend_from_slice("Hello 世界".as_bytes());
    assert_eq!(decode_text_bytes(&u8bom), "Hello 世界");

    // GBK bytes for "中文" (0xD6 0xD0 0xCE 0xC4)
    let gbk = vec![0xD6, 0xD0, 0xCE, 0xC4];
    assert_eq!(decode_text_bytes(&gbk), "中文");
}

#[test]
fn test_probe_fchk_header_early_stop_and_size_guard() {
    let dir = std::env::temp_dir().join("molforge_fchk_probe_test");
    let _ = std::fs::create_dir_all(&dir);
    let p = dir.join("synthetic.fchk");
    let mut data = String::from(
        "Caffeine Synthetic FCHK\n\
SP        RHF                                                         STO-3G\n\
Number of atoms                            I               24\n\
Charge                                     I                0\n\
Multiplicity                               I                1\n\
Number of basis functions                  I              106\n",
    );
    // Append > 200 KiB trailing data to ensure probe only reads head.
    data.push_str(&"0.00000000E+00 ".repeat(16000));
    std::fs::write(&p, data.as_bytes()).expect("write synthetic fchk");

    let probe = probe_fchk_header(&p).expect("probe fchk header");
    assert_eq!(probe.title, "Caffeine Synthetic FCHK");
    assert_eq!(probe.number_of_atoms, Some(24));
    assert_eq!(probe.number_of_basis, Some(106));
    assert_eq!(probe.charge, Some(0));
    assert_eq!(probe.multiplicity, Some(1));
    assert!(probe.file_bytes > 200_000);

    // Size guard must reject when file > limit
    assert!(check_file_size_limit(&p, 1024).is_err());
    assert!(check_file_size_limit(&p, 10_000_000).is_ok());

    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir(&dir);
}

#[test]
fn test_multiwfn_version_gate_38_vs_2026() {
    let v38 = parse_multiwfn_banner_version("Multiwfn -- A Multifunctional Wavefunction Analyzer\nVersion 3.8(dev), release date: 2024-09-12");
    assert_eq!(v38, MultiwfnVersion::Legacy38);
    assert!(multiwfn_menu_commands("hly", true, &v38).is_err());
    assert_eq!(multiwfn_menu_commands("esp", true, &v38).unwrap(), "12\n0\n-1\n-1\nq\n");

    let v2026 = parse_multiwfn_banner_version("Multiwfn 2026.12.11 release");
    assert_eq!(v2026, MultiwfnVersion::Modern2026);
    assert_eq!(multiwfn_menu_commands("hly", true, &v2026).unwrap(), "7\n27\n1\nn\n0\nq\n");
}
