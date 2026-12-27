//! Les briques du format : petit-boutiste, blocs emboîtés qui annoncent leur taille.
//! Un fichier vient d'inconnus : rien ne se lit hors de son bloc.

const CUT: &str = "GLL abîmé ou d'une forme inconnue";

pub struct Reader<'a> {
    all: &'a [u8],
    at: usize,
    end: usize,
}

impl<'a> Reader<'a> {
    pub fn new(all: &'a [u8]) -> Self {
        Self::at(all, 0)
    }

    pub fn at(all: &'a [u8], at: usize) -> Self {
        Self { all, at, end: all.len() }
    }

    pub fn position(&self) -> usize {
        self.at
    }

    pub fn skip_to(&mut self, at: usize) -> Result<(), String> {
        self.take(at.checked_sub(self.at).ok_or(CUT)?).map(drop)
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.end).ok_or(CUT)?;
        let out = &self.all[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        Ok(self.take(N)?.try_into().expect("la taille demandée"))
    }

    pub fn u32(&mut self) -> Result<u32, String> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn f64(&mut self) -> Result<f64, String> {
        self.array().map(f64::from_le_bytes)
    }

    /// Taille sur deux octets, puis de l'UTF-8 ; à défaut, un octet par lettre, en latin-1.
    pub fn text(&mut self) -> Result<String, String> {
        let n = u16::from_le_bytes(self.array()?);
        let bytes = self.take(n.into())?;
        Ok(std::str::from_utf8(bytes).map_or_else(|_| bytes.iter().map(|b| char::from(*b)).collect(), String::from))
    }

    /// Sa taille, elle comprise, puis sa version.
    pub fn chunk(&mut self) -> Result<Reader<'a>, String> {
        let start = self.at;
        let size = self.u32()? as usize;
        self.at = start;
        if size < 8 {
            return Err(CUT.into());
        }
        self.take(size)?;
        Ok(Reader { all: self.all, at: start + 8, end: start + size })
    }

    /// Un bloc qui compte les siens.
    pub fn list(&mut self) -> Result<Vec<Reader<'a>>, String> {
        self.chunk()?.items()
    }

    /// Le contenu d'un tel bloc.
    pub fn items(mut self) -> Result<Vec<Reader<'a>>, String> {
        let inside = &mut self;
        let n = inside.u32()? as usize;
        // Chacun fait au moins huit octets : un compte faux ne réserve pas de mémoire.
        if n > (inside.end - inside.at) / 8 {
            return Err(CUT.into());
        }
        (0..n).map(|_| inside.chunk()).collect()
    }

    /// Le n-ième nombre en partant de la fin du bloc.
    pub fn last_f64(&self, n: usize) -> Option<f64> {
        let at = self.end.checked_sub(8 * n).filter(|at| *at >= self.at)?;
        Reader { all: self.all, at, end: self.end }.f64().ok()
    }

    /// Des écarts d'une valeur à la suivante, par huit. Chaque groupe dit sur combien de bits
    /// il écrit les siens. Le premier bit lu est le plus faible.
    pub fn packed(&mut self, count: usize) -> Result<Vec<i64>, String> {
        let mut s = self.chunk()?;
        s.u32()?;
        let same = s.u32()? as usize == count;
        let words = s.u32()? as usize;
        let mut bits = Bits { bytes: s.take(words.checked_mul(2).ok_or(CUT)?)?, at: 0 };
        if !same || s.at != s.end {
            return Err(CUT.into());
        }
        let (mut out, mut value) = (Vec::with_capacity(count), 0i64);
        while out.len() < count {
            let width = bits.read(4)? + 1;
            for _ in 0..(count - out.len()).min(8) {
                let raw = bits.read(width)? as i64;
                value += if raw >> (width - 1) == 1 { raw - (1 << width) } else { raw };
                out.push(value);
            }
        }
        if bits.bytes.len() * 8 - bits.at >= 16 {
            return Err(CUT.into());
        }
        Ok(out)
    }
}

struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    /// 16 bits au plus.
    fn read(&mut self, n: u32) -> Result<u32, String> {
        let first = self.at / 8;
        self.at += n as usize;
        if self.at > self.bytes.len() * 8 {
            return Err(CUT.into());
        }
        let three = (0..3).map(|i| u32::from(self.bytes.get(first + i).copied().unwrap_or(0)) << (8 * i)).sum::<u32>();
        Ok(three >> ((self.at - n as usize) % 8) & ((1 << n) - 1))
    }
}
