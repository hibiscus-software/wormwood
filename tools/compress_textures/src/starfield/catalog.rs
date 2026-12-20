/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Yale Bright Star Catalogue (5th rev., Hoffleit & Warren 1991) in NASA
//! HEASARC's TDAT format (`heasarc_bsc5p.tdat.gz`).
//!
//! TDAT: a header with `field[name] = type ...` lines in column order, then
//! `|`-separated rows between `<DATA>` and `<END>`. Only `name`, `ra`, `dec`
//! (J2000 degrees), `vmag` and `bv_color` are used.

use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
};

use flate2::read::GzDecoder;

/// One usable catalogue star.
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogStar {
    pub name: String,
    pub ra_deg: f64,
    pub dec_deg: f64,
    pub v: f64,
    /// B−V colour index, when listed.
    pub bv: Option<f64>,
}

/// Parse result: stars plus the number of rows skipped (no position or V).
#[derive(Debug)]
pub struct Catalog {
    pub stars: Vec<CatalogStar>,
    pub rows: usize,
    pub skipped: usize,
}

/// Reads a (possibly gzipped) TDAT file.
pub fn load(path: &Path) -> Result<Catalog, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let reader: Box<dyn Read> = if path.extension().is_some_and(|e| e == "gz") {
        Box::new(GzDecoder::new(file))
    } else {
        Box::new(file)
    };
    parse(BufReader::new(reader)).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn parse(reader: impl BufRead) -> Result<Catalog, String> {
    let mut fields: Vec<String> = Vec::new();
    let mut in_data = false;
    let mut columns: Option<[usize; 5]> = None;
    let mut catalog = Catalog {
        stars: Vec::new(),
        rows: 0,
        skipped: 0,
    };
    for line in reader.lines() {
        let line = line.map_err(|e| e.to_string())?;
        let line = line.trim_end();
        if !in_data {
            if let Some(rest) = line.strip_prefix("field[") {
                if let Some(end) = rest.find(']') {
                    fields.push(rest[..end].to_string());
                }
            } else if line == "<DATA>" {
                in_data = true;
                let find = |name: &str| {
                    fields
                        .iter()
                        .position(|f| f == name)
                        .ok_or_else(|| format!("TDAT header has no `{name}` field"))
                };
                columns = Some([
                    find("name")?,
                    find("ra")?,
                    find("dec")?,
                    find("vmag")?,
                    find("bv_color")?,
                ]);
            }
            continue;
        }
        if line == "<END>" {
            break;
        }
        if line.is_empty() {
            continue;
        }
        let [name, ra, dec, vmag, bv] = columns.expect("set at <DATA>");
        catalog.rows += 1;
        let values: Vec<&str> = line.split('|').map(str::trim).collect();
        let number = |i: usize| values.get(i).and_then(|v| v.parse::<f64>().ok());
        match (number(ra), number(dec), number(vmag)) {
            (Some(ra_deg), Some(dec_deg), Some(v))
                if (0.0..=360.0).contains(&ra_deg) && (-90.0..=90.0).contains(&dec_deg) =>
            {
                catalog.stars.push(CatalogStar {
                    name: values.get(name).copied().unwrap_or("").to_string(),
                    ra_deg,
                    dec_deg,
                    v,
                    bv: number(bv),
                });
            }
            _ => catalog.skipped += 1,
        }
    }
    if !in_data {
        return Err("no <DATA> section".into());
    }
    Ok(catalog)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Header fields in the real file's order, and real rows (HR 2491 Sirius,
    /// HR 424 Polaris), plus a row without a position and one without V.
    const FIXTURE: &str = "<HEADER>
table_name = heasarc_bsc5p
field[ads] = char6  [meta.id.cross] (index) // ADS Catalog Designation
field[ads_comp] = char2  [meta.id.cross] (index) // ADS Letter Identification
field[alt_name] = char16  [meta.id] (index) // Alternate Name
field[bii] = float4:.5f_degree [pos.galactic.lat] (index) // Galactic Latitude
field[bv_color] = float4:.2f  [phot.color] (index) // B-V Color Magnitude
field[bv_uncert] = char2  [meta.code.error] (index) // B-V Uncertainty Flag
field[cdec] = char8  [pos.eq.dec]  // Declination, Sexagesimal, J2000
field[cdec_1950] = char8  [pos.eq.dec]  // Declination, Sexagesimal, B1950
field[class] = int2  [src.class] (index) // Browse Classification
field[cra] = char8  [pos.eq.ra]  // Right Ascension, Sexagesimal, J2000
field[cra_1950] = char8  [pos.eq.ra]  // Right Ascension, Sexagesimal, B1950
field[dec] = float8:.5f_degree [pos.eq.dec;meta.main] (key) // Declination, J2000
field[dec_1900] = float8:.5f_degree [pos.eq.dec]  // Declination, B1900
field[dec_1950] = float8:.5f_degree [pos.eq.dec] (index) // Declination, B1950
field[dm_cat] = char2  [meta.id.cross]  // Durchmusterung Catalog ID
field[dm_num] = char10  [meta.id.cross] (index) // Durchmusterung Number
field[fk5] = int2  [meta.id.cross] (index) // FK5 Star Number
field[glat] = float4:.2f_degree [pos.galactic.lat]  // Original Galactic Latitude
field[glon] = float4:.2f_degree [pos.galactic.lon]  // Original Galactic Longitude
field[hd] = int4  [meta.id.cross] (index) // Henry Draper Catalog Number
field[hr] = int2  [meta.id.cross] (index) // Harvard Revised BS Number
field[ir_flag] = char2  [meta.ref] (index) // Infrared Source Flag [I]
field[lii] = float4:.5f_degree [pos.galactic.lon] (index) // Galactic Longitude
field[m_cnt] = int2  [meta.number]  // Number of Components
field[m_id] = char4  [meta.code]  // Identification of Double
field[m_mdiff] = float4:.1f  [phot.mag;arith.diff]  // Magnitude Difference
field[m_sep] = float4  [pos.angDistance]  // Separation of Components
field[multiple] = char2  [meta.code.multip] (index) // Double or Multiple System Flag
field[name] = char12  [meta.id;meta.main] (index) // Source Designation
field[note] = char2  [meta.note]  // Notation Flag [*]
field[par_code] = char2  [meta.code;pos.parallax.trig] (index) // Parallax Code
field[parallax] = float4:.3f_arcsec [pos.parallax.trig] (index) // Parallax (arcsec)
field[pmdec] = float4:.3f_arcsec/yr [pos.pm;pos.eq.dec] (index) // Proper Motion Dec
field[pmra] = float4:.3f_arcsec/yr [pos.pm;pos.eq.ra] (index) // Proper Motion RA
field[ra] = float8:.5f_degree [pos.eq.ra;meta.main] (key) // Right Ascension, J2000
field[ra_1900] = float8:.5f_degree [pos.eq.ra]  // Right Ascension, B1900
field[ra_1950] = float8:.5f_degree [pos.eq.ra] (index) // Right Ascension, B1950
field[radvel] = int2_km/s [spect.dopplerVeloc] (index) // Radial Velocity
field[radvel_comm] = char4  [meta.note;spect.dopplerVeloc]  // Radial Velocity Comments
field[ri_code] = char2  [meta.code;phot.color] (index) // R-I Systems Codes
field[ri_color] = float4:.2f  [phot.color] (index) // R-I in Systems Specified
field[rotvel] = int2_km/s [phys.veloc.rotat] (index) // Rotational Velocity
field[rotvel_comm] = char2  [meta.code.error;phys.veloc.rotat]  // Rotational Velocity Comments
field[rotvel_uncert] = char2  [meta.code.error]  // Rotational Velocity Uncertainty Flag
field[sao] = int4  [meta.id.cross] (index) // SAO Catalog Number
field[spect_code] = char2  [meta.code;src.spType] (index) // Spectral Type Code
field[spect_type] = char20  [src.spType] (index) // Spectral Type of Source
field[ub_color] = float4:.2f  [phot.color] (index) // U-B Color Magnitude
field[ub_uncert] = char2  [meta.code.error] (index) // U-B Uncertainty Flag
field[var_id] = char10  [meta.id] (index) // Variable Star Identification
field[vmag] = float4:5.2f  [phot.mag;em.opt.V] (index) // Photographic Magnitude
field[vmag_code] = char2  [meta.code;phot.mag;em.opt.V] (index) // Magnitude Code
field[vmag_uncert] = char2  [meta.code;phot.mag;em.opt.V]  // Magnitude Uncertainty Flag
#
<DATA>
5423||9Alp CMa|-8.8903|0||-164258|-163947|2315|064508.9|064254.8|-16.7161|-16.56666666789|-16.663|BD|-16 1591|257|-8.88|227.22|48915|2491|I|227.23|4|AB|10.3|11.2||HR 2491|*||0.375|-1.205|-0.553|101.2871|100.185833327|100.7283|-8|SBO||-0.03|13|||151881||A1Vm|-0.05|||-1.46|||
1477||1Alp UMi|26.4615|0.6||+891551|+890144|2471|023148.7|014857.7|89.2642|88.76666666739|89.0289|BD|+88    8|907|26.46|123.28|8890|424||123.281|5|AB|6.8|18.4||HR 424|*||0.007|-0.015|0.038|37.9529|20.64041666985|27.2404|-17|SBO||0.31|17|||308|v|F7:Ib-II|0.38||Alp UMi|2.02|||
<END>
";

    /// The fixture with two extra rows derived from Sirius' row: one with
    /// every field but the name blank (a removed entry), one without V.
    fn fixture_with_incomplete_rows() -> String {
        let sirius = FIXTURE
            .lines()
            .find(|l| l.contains("HR 2491"))
            .unwrap()
            .to_string();
        let columns: Vec<&str> = sirius.split('|').collect();
        let blank_except = |keep: &[usize], name: &str| -> String {
            (0..columns.len())
                .map(|i| match i {
                    28 => name.to_string(),
                    i if keep.contains(&i) => columns[i].to_string(),
                    _ => String::new(),
                })
                .collect::<Vec<_>>()
                .join("|")
        };
        let removed = blank_except(&[], "HR 92");
        // Columns 11 and 34 are dec and ra; vmag (50) stays blank.
        let no_v = blank_except(&[11, 34], "HR 93");
        FIXTURE.replace("<END>", &format!("{removed}\n{no_v}\n<END>"))
    }

    #[test]
    fn parses_fixture_rows_and_skips_incomplete_ones() {
        let text = fixture_with_incomplete_rows();
        let catalog = parse(text.as_bytes()).unwrap();
        assert_eq!(catalog.rows, 4);
        assert_eq!(catalog.skipped, 2);
        assert_eq!(catalog.stars.len(), 2);
        let sirius = &catalog.stars[0];
        assert_eq!(sirius.name, "HR 2491");
        assert!((sirius.ra_deg - 101.2871).abs() < 1e-9);
        assert!((sirius.dec_deg + 16.7161).abs() < 1e-9);
        assert!((sirius.v + 1.46).abs() < 1e-9);
        assert_eq!(sirius.bv, Some(0.0));
        let polaris = &catalog.stars[1];
        assert_eq!(polaris.name, "HR 424");
        assert!((polaris.dec_deg - 89.2642).abs() < 1e-9);
        assert_eq!(polaris.bv, Some(0.6));
    }

    #[test]
    fn missing_data_section_is_an_error() {
        assert!(parse("field[name] = char12\n".as_bytes()).is_err());
    }
}
