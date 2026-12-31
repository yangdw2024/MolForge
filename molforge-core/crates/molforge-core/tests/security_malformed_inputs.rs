//! Security & robustness regression suite for `molforge-core`.
//!
//! Every case in this file is a *malformed or adversarial* input. The invariant
//! under test is **zero panics**: every public entry point must either return a
//! `Result` (Ok or Err) or produce a value, never unwind the stack. These are
//! deliberately not "happy path" correctness tests — they guard against remote /
//! file-driven denial-of-service and crash vectors (NaN coordinates, out-of-range
//! bond indices, self-loop bonds, truncated binaries, malformed XML/MOL/PDB).

use molforge_core::cdxml::{parse_cdxml, write_cdxml, CdxmlExportOptions};
use molforge_core::chemistry::validate_chemistry;
use molforge_core::io::{
    export_mforge_bytes, import_mforge_bytes, parse_mol_v2000, parse_pdb, parse_sdf_records,
    parse_xyz, split_sdf_records, write_mol_v2000,
};
use molforge_core::layout2d::declash_aliphatic_only_2d;
use molforge_core::linter::lint_molecule;
use molforge_core::model::{Bond, BondStereo, Molecule};

/// Build a molecule whose bond table is *deliberately* corrupt:
/// one dangling bond (references a non-existent atom id) and one self-loop.
fn malformed_bond_graph() -> Molecule {
    let mut mol = Molecule::new("malformed-bonds");
    let a = mol.push_atom(6, [0.0, 0.0, 0.0], [0.0, 0.0]);
    let b = mol.push_atom(6, [1.5, 0.0, 0.0], [1.5, 0.0]);
    mol.bonds.push(Bond {
        id: 0,
        a,
        b: 999_999, // dangling: atom id never allocated
        order: 1,
        aromatic: false,
        stereo: BondStereo::None,
    });
    mol.bonds.push(Bond {
        id: 1,
        a: b,
        b, // self-loop
        order: 2,
        aromatic: false,
        stereo: BondStereo::None,
    });
    mol.reindex();
    mol
}

#[test]
fn xyz_malformed_coordinates_and_lines_never_panic() {
    // NaN / +/-inf coordinates must be tolerated (no panic, no NaN in sort key).
    let nan_xyz = "3\nnan coords\nC NaN inf 0.0\nO inf -inf 1.0\nN NaN NaN NaN\n";
    let _ = parse_xyz(nan_xyz, "nan");

    // Atom count far larger than the number of lines actually present (truncated).
    let truncated = "9999999999\ncomment\nC 0.0 0.0 0.0\n";
    assert!(parse_xyz(truncated, "truncated").is_ok());

    // Fewer tokens than needed on an atom line.
    let short_line = "2\ncomment\nC 0.0 0.0\nO\n";
    let _ = parse_xyz(short_line, "short-line");

    // A single oversized whitespace-heavy line must not blow the stack or panic.
    let mut huge = String::from("1\ncomment\nC ");
    huge.push_str(&"1.0 ".repeat(50_000));
    huge.push_str("2.0 3.0\n");
    assert!(parse_xyz(&huge, "huge-line").is_ok());

    // Empty input and non-numeric counts are rejected gracefully.
    assert!(parse_xyz("", "empty").is_err());
    assert!(parse_xyz("abc\ncomment\nC 0 0 0\n", "bad-count").is_err());
}

#[test]
fn malformed_bond_graph_never_panics_across_all_entry_points() {
    let mol = malformed_bond_graph();

    let _report = lint_molecule(&mol, &[]);
    let _validation = validate_chemistry(&mol);
    let _declash = declash_aliphatic_only_2d(&mol, 6);
    let _cdxml = write_cdxml(&mol, &CdxmlExportOptions::default());
    let _mol = write_mol_v2000(&mol);
}

#[test]
fn empty_molecule_never_panics_across_all_entry_points() {
    let mol = Molecule::new("empty");

    let report = lint_molecule(&mol, &[]);
    assert_eq!(report.error_count, 0);
    let validation = validate_chemistry(&mol);
    assert!(validation.valid);
    let _declash = declash_aliphatic_only_2d(&mol, 6);
    let cdxml = write_cdxml(&mol, &CdxmlExportOptions::default());
    assert!(!cdxml.is_empty());
    let mol2000 = write_mol_v2000(&mol);
    assert!(!mol2000.is_empty());
}

#[test]
fn import_mforge_bytes_corrupted_truncated_and_malicious_magic_never_panic() {
    // Malicious magic number (not a ZIP).
    assert!(import_mforge_bytes(b"NOT_A_ZIP_MAGIC").is_err());
    // Empty stream.
    assert!(import_mforge_bytes(&[]).is_err());
    // PK magic followed by garbage (truncated header).
    assert!(import_mforge_bytes(&[0x50, 0x4B, 0x03, 0x04, 0x00, 0x00]).is_err());
    // Deterministic pseudo-random bytes.
    let mut junk = vec![0u8; 4096];
    for (i, byte) in junk.iter_mut().enumerate() {
        *byte = ((i * 2_654_435_761) & 0xFF) as u8;
    }
    assert!(import_mforge_bytes(&junk).is_err());

    // Corrupt a *valid* archive: truncate it and flip bytes in the middle.
    let mut mol = Molecule::new("roundtrip");
    mol.push_atom(6, [0.0, 0.0, 0.0], [0.0, 0.0]);
    mol.push_atom(8, [1.2, 0.0, 0.0], [1.2, 0.0]);
    let valid = export_mforge_bytes(&mol).expect("valid molecule must export");

    let truncated = &valid[..valid.len() / 2];
    let _ = import_mforge_bytes(truncated); // must not panic

    let mut flipped = valid.clone();
    for b in flipped.iter_mut().skip(16).take(64) {
        *b ^= 0xA5;
    }
    let _ = import_mforge_bytes(&flipped); // must not panic
}

#[test]
fn parse_cdxml_malformed_xml_never_panics() {
    let cases: &[&str] = &[
        "",
        "<CDXML>",
        "<CDXML><page><fragment><n id=\"1\" p=\"1 2\"",
        "<CDXML><page><fragment><n id=\"x\" Element=\"C\" p=\"1 2\"></n></fragment></page></CDXML>",
        "<not-a-cdxml>",
        "garbage <<<< > > >",
        "<CDXML><b B=\"999\" E=\"999\"/></CDXML>",
        "<CDXML><graphic BoundingBox=\"bad\"/></CDXML>",
    ];
    for case in cases {
        let _ = parse_cdxml(case, "fallback");
    }
}

#[test]
fn parse_mol_v2000_malformed_never_panics() {
    let cases: &[&str] = &[
        "",
        "short",
        "name\n  prog\n  comment\n  2  1  0  0  0  0  0  0  0  0999 V2000\n",
        "name\n\n\n  1  1  0  0  0  0  0  0  0  0999 V2000\n  0.0000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n  999 999  1  0  0  0  0\n",
        "name\n\n\n  999999  0  0  0  0  0  0  0  0  0999 V2000\n",
        "name\n\n\n  abc  0  0  0  0  0  0  0  0  0999 V2000\n",
    ];
    for case in cases {
        let _ = parse_mol_v2000(case, "fallback");
    }
}

#[test]
fn parse_pdb_malformed_never_panics() {
    let cases: &[&str] = &[
        "",
        "garbage line\n",
        "ATOM  broken\n",
        "ATOM      1  C   RES A   1       xxxx   0.000   0.000  1.00  0.00           C\n",
        "HETATM    1  C   MOL A   1       0.000   0.000   0.000  1.00  0.00          XX\n",
        "CONECT 1 999\n",
        "CRYST1   10.000   20.000   30.000  90.00  90.00  90.00 P 1           1\n",
    ];
    for case in cases {
        let _ = parse_pdb(case, "fallback");
    }
}

#[test]
fn parse_sdf_multi_record_and_corrupt_middle_record_isolated() {
    let mut m1 = Molecule::new("methane");
    m1.push_atom(6, [0.0, 0.0, 0.0], [0.0, 0.0]);
    let mut m2 = Molecule::new("water");
    m2.push_atom(8, [0.0, 0.0, 0.0], [0.0, 0.0]);
    m2.push_atom(1, [0.96, 0.0, 0.0], [0.96, 0.0]);

    let sdf = format!(
        "{}\r\n$$$$\r\ncorrupt_record\r\n\r\n\r\n$$$$\r\n{}\r\n$$$$\r\n",
        write_mol_v2000(&m1),
        write_mol_v2000(&m2)
    );
    let chunks = split_sdf_records(&sdf);
    assert_eq!(chunks.len(), 3);

    let parsed = parse_sdf_records(&sdf, "lib");
    assert_eq!(parsed.len(), 3);
    assert!(parsed[0].is_ok());
    assert!(parsed[1].is_err());
    assert!(parsed[2].is_ok());
    assert_eq!(parsed[0].as_ref().map(|m| m.atoms.len()).unwrap_or(0), 1);
    assert_eq!(parsed[2].as_ref().map(|m| m.atoms.len()).unwrap_or(0), 2);

    // Empty / delimiter-only SDF never panics
    assert!(split_sdf_records("").is_empty());
    assert!(split_sdf_records("$$$$\n$$$$\n").is_empty());
}
