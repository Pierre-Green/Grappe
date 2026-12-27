//! Tableaux `.npy`. L'en-tête est un littéral Python : il est lu par un analyseur qui
//! ne connaît que ses trois champs, jamais évalué.

const MAGIC: &[u8; 6] = b"\x93NUMPY";
/// De quoi lire l'en-tête d'un tableau sans le charger.
pub const HEAD_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `<c8`
    Complex64,
    /// `<f8`
    F64,
    /// `<f4`
    F32,
}

impl Kind {
    pub fn code(self) -> &'static str {
        match self {
            Kind::Complex64 => "<c8",
            Kind::F64 => "<f8",
            Kind::F32 => "<f4",
        }
    }
    fn size(self) -> u64 {
        if self == Kind::F32 { 4 } else { 8 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub kind: Kind,
    pub shape: Vec<u64>,
    data_offset: usize,
}

/// Ce qui reste à lire de l'en-tête.
struct Text<'a>(&'a str);

impl<'a> Text<'a> {
    fn take(&mut self, token: &str) -> bool {
        self.0 = self.0.trim_start_matches(' ');
        let rest = self.0.strip_prefix(token);
        self.0 = rest.unwrap_or(self.0);
        rest.is_some()
    }
    fn expect(&mut self, token: &str) -> Result<(), String> {
        if self.take(token) { Ok(()) } else { Err(format!("en-tête .npy : {token:?} attendu")) }
    }
    fn quoted(&mut self) -> Result<&'a str, String> {
        self.expect("'")?;
        let (word, rest) = self.0.split_once('\'').ok_or("en-tête .npy : texte non fermé")?;
        self.0 = rest;
        Ok(word)
    }
    fn number(&mut self) -> Result<u64, String> {
        self.0 = self.0.trim_start_matches(' ');
        let end = self.0.find(|c: char| !c.is_ascii_digit()).unwrap_or(self.0.len());
        let (digits, rest) = self.0.split_at(end);
        self.0 = rest;
        digits.parse().map_err(|_| "en-tête .npy : dimension illisible".into())
    }
}

/// Lit l'en-tête et vérifie que le fichier a exactement la taille annoncée.
/// `head` : au moins ses `HEAD_BYTES` premiers octets, ou tout le fichier.
pub fn header(head: &[u8], file_bytes: u64) -> Result<Header, String> {
    if head.len() < 10 || &head[..6] != MAGIC {
        return Err("ce n'est pas un fichier .npy".into());
    }
    let (start, length): (usize, usize) = match head[6] {
        1 => (10, u16::from_le_bytes([head[8], head[9]]) as usize),
        2 | 3 if head.len() >= 12 => (12, u32::from_le_bytes([head[8], head[9], head[10], head[11]]) as usize),
        v => return Err(format!("version .npy inconnue : {v}")),
    };
    let data_offset = start.saturating_add(length);
    let raw = head.get(start..data_offset).ok_or("en-tête .npy trop long ou coupé")?;
    let raw = std::str::from_utf8(raw).map_err(|_| "en-tête .npy illisible")?;

    let mut text = Text(raw.trim_end_matches(['\n', ' ']));
    let (mut kind, mut fortran, mut shape) = (None, None, None);
    text.expect("{")?;
    while !text.take("}") {
        let key = text.quoted()?;
        text.expect(":")?;
        let repeated = match key {
            "descr" => {
                let code = text.quoted()?;
                let known = [Kind::Complex64, Kind::F64, Kind::F32].into_iter().find(|k| k.code() == code);
                kind.replace(known.ok_or_else(|| format!("type .npy non admis : {code}"))?).is_some()
            }
            "fortran_order" => {
                let yes = text.take("True");
                if !yes {
                    text.expect("False")?;
                }
                fortran.replace(yes).is_some()
            }
            "shape" => {
                text.expect("(")?;
                let mut out = Vec::new();
                while !text.take(")") {
                    out.push(text.number()?);
                    if !text.take(",") {
                        text.expect(")")?;
                        break;
                    }
                }
                shape.replace(out).is_some()
            }
            other => return Err(format!("en-tête .npy : champ inconnu {other:?}")),
        };
        if repeated {
            return Err(format!("en-tête .npy : {key} en double"));
        }
        if !text.take(",") {
            text.expect("}")?;
            break;
        }
    }
    if !text.0.is_empty() {
        return Err("en-tête .npy : texte en trop".into());
    }
    let (Some(kind), Some(fortran), Some(shape)) = (kind, fortran, shape) else {
        return Err("en-tête .npy incomplet".into());
    };
    if fortran {
        return Err("tableau .npy en ordre Fortran : ordre C attendu".into());
    }
    let expected = shape.iter().try_fold(kind.size(), |n, d| n.checked_mul(*d));
    if expected.and_then(|n| n.checked_add(data_offset as u64)) != Some(file_bytes) {
        return Err(format!("tableau .npy : {file_bytes} octets ne correspondent pas à {} {shape:?}", kind.code()));
    }
    Ok(Header { kind, shape, data_offset })
}

fn write(kind: Kind, shape: &[usize], data: impl Iterator<Item = u8>) -> Vec<u8> {
    let dims: String = shape.iter().map(|d| format!("{d}, ")).collect();
    let mut text = format!("{{'descr': '{}', 'fortran_order': False, 'shape': ({}), }}", kind.code(), dims.trim_end());
    // Données alignées sur 64 octets, comme NumPy.
    let padded = (10 + text.len() + 1).next_multiple_of(64) - 10;
    text.push_str(&" ".repeat(padded - text.len() - 1));
    text.push('\n');
    let mut out = [&MAGIC[..], &[1, 0], &(padded as u16).to_le_bytes(), text.as_bytes()].concat();
    out.extend(data);
    out
}

/// Écrit un tableau `<c8`, `[re, im]` par valeur, dernière dimension la plus rapide.
pub fn write_complex(shape: &[usize], values: &[[f32; 2]]) -> Vec<u8> {
    assert_eq!(shape.iter().product::<usize>(), values.len());
    write(Kind::Complex64, shape, values.iter().flatten().flat_map(|v| v.to_le_bytes()))
}

pub fn write_f64(shape: &[usize], values: &[f64]) -> Vec<u8> {
    assert_eq!(shape.iter().product::<usize>(), values.len());
    write(Kind::F64, shape, values.iter().flat_map(|v| v.to_le_bytes()))
}

/// Tableau `<c8` entier.
pub fn read_complex(bytes: &[u8]) -> Result<(Vec<u64>, Vec<[f32; 2]>), String> {
    let h = header(bytes, bytes.len() as u64)?;
    if h.kind != Kind::Complex64 {
        return Err(format!("tableau complexe attendu, {} trouvé", h.kind.code()));
    }
    let float = |b: &[u8]| f32::from_le_bytes(b.try_into().expect("4 octets"));
    let values = bytes[h.data_offset..].chunks_exact(8).map(|b| [float(&b[..4]), float(&b[4..])]).collect();
    Ok((h.shape, values))
}

/// Tableau réel entier, `<f8` ou `<f4`.
pub fn read_real(bytes: &[u8]) -> Result<(Vec<u64>, Vec<f64>), String> {
    let h = header(bytes, bytes.len() as u64)?;
    let data = &bytes[h.data_offset..];
    let values = match h.kind {
        Kind::F64 => data.chunks_exact(8).map(|b| f64::from_le_bytes(b.try_into().expect("8 octets"))).collect(),
        Kind::F32 => data.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().expect("4 octets")) as f64).collect(),
        Kind::Complex64 => return Err("tableau réel attendu, <c8 trouvé".into()),
    };
    Ok((h.shape, values))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(text: &str, data: usize) -> Vec<u8> {
        let mut out = [&MAGIC[..], &[1, 0], &(text.len() as u16).to_le_bytes(), text.as_bytes()].concat();
        out.resize(out.len() + data, 0);
        out
    }

    #[test]
    fn arrays_come_back_bit_for_bit() {
        // NaN marque une direction non mesurée : ses bits aussi doivent revenir.
        let values = [[1.0, -0.0], [f32::NAN, f32::MIN_POSITIVE], [0.1, 3e30], [0.0, -1.5]];
        let bytes = write_complex(&[2, 2], &values);
        let (shape, back) = read_complex(&bytes).unwrap();
        assert_eq!(shape, [2, 2]);
        let bits = |v: &[[f32; 2]]| v.iter().flatten().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&back), bits(&values));
        assert_eq!(write_complex(&[2, 2], &back), bytes);
        assert_eq!(read_real(&write_f64(&[3], &[1.0, 0.1, -2.0])).unwrap(), (vec![3], vec![1.0, 0.1, -2.0]));
    }

    #[test]
    fn a_numpy_header_is_read() {
        let text = "{'descr': '<c8', 'fortran_order': False, 'shape': (2, 3), }          \n";
        let h = header(&raw(text, 48), raw(text, 48).len() as u64).unwrap();
        assert_eq!((h.kind, h.shape), (Kind::Complex64, vec![2, 3]));
    }

    #[test]
    fn hostile_headers_are_refused() {
        for (text, data) in [
            ("{'descr': '|O', 'fortran_order': False, 'shape': (1,), }", 8),
            ("{'descr': '>f8', 'fortran_order': False, 'shape': (1,), }", 8),
            ("{'descr': '<f8', 'fortran_order': True, 'shape': (1,), }", 8),
            ("{'descr': '<f8', 'fortran_order': False, 'shape': (2,), }", 8),
            ("{'descr': '<f8', 'fortran_order': False, 'shape': (-1,), }", 8),
            ("{'descr': '<f8', 'fortran_order': False, 'shape': (4294967296, 4294967296), }", 0),
            ("{'descr': '<f8', 'fortran_order': False, 'shape': (1,), 'x': 1}", 8),
            ("{'descr': '<f8', 'descr': '<f8', 'fortran_order': False, 'shape': (1,)}", 8),
            ("{'descr': '<f8', 'fortran_order': False}", 8),
            ("{'descr': '<f8', 'fortran_order': False, 'shape': (1,)} + f()", 8),
            ("__import__('os')", 8),
        ] {
            let bytes = raw(text, data);
            assert!(header(&bytes, bytes.len() as u64).is_err(), "{text}");
        }
        assert!(header(b"\x93NUMPY\x01\x00\xff\xff", 10).is_err());
        assert!(header(b"PK", 2).is_err());
    }
}
