//! QR codes, made and read on this PC. Making: a page's address (byte mode, error correction level M, every
//! size from 1 to 40), so no address is sent to a QR website.

/// Check words in each block, and the number of blocks, for sizes 1 to 40 at level M.
const CHECK: [usize; 40] = [10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28];
const BLOCKS: [usize; 40] = [1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49];

/// Modules left for words once the fixed patterns are drawn.
fn raw_modules(version: usize) -> usize {
    let mut n = (16 * version + 128) * version + 64;
    if version >= 2 {
        let align = version / 7 + 2;
        n -= (25 * align - 10) * align - 55;
        if version >= 7 {
            n -= 36;
        }
    }
    n
}

fn data_words(version: usize) -> usize {
    raw_modules(version) / 8 - CHECK[version - 1] * BLOCKS[version - 1]
}

/// Multiplication in the field QR codes use.
fn times(x: u8, y: u8) -> u8 {
    let mut z: u32 = 0;
    for i in (0..8).rev() {
        z = (z << 1) ^ ((z >> 7) * 0x11D);
        z ^= u32::from((y >> i) & 1) * u32::from(x);
    }
    z as u8
}

/// Reed-Solomon check words for one block.
fn check_words(data: &[u8], count: usize) -> Vec<u8> {
    let mut divisor = vec![0u8; count];
    divisor[count - 1] = 1;
    let mut root = 1u8;
    for _ in 0..count {
        for j in 0..count {
            divisor[j] = times(divisor[j], root);
            if j + 1 < count {
                divisor[j] ^= divisor[j + 1];
            }
        }
        root = times(root, 2);
    }
    let mut rest = vec![0u8; count];
    for b in data {
        let factor = b ^ rest.remove(0);
        rest.push(0);
        for (r, d) in rest.iter_mut().zip(&divisor) {
            *r ^= times(*d, factor);
        }
    }
    rest
}

/// The text as data words: mode, length, the bytes, then filler.
fn payload(text: &[u8], version: usize) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::new();
    let mut put = |value: usize, length: usize| bits.extend((0..length).rev().map(|i| (value >> i) & 1 == 1));
    put(0b0100, 4);
    put(text.len(), if version <= 9 { 8 } else { 16 });
    for b in text {
        put(usize::from(*b), 8);
    }
    let room = data_words(version) * 8;
    bits.resize((bits.len() + 4).min(room), false);
    bits.resize(bits.len().div_ceil(8) * 8, false);
    let mut words: Vec<u8> = bits.chunks(8).map(|c| c.iter().fold(0, |a, b| a << 1 | u8::from(*b))).collect();
    for filler in [0xEC, 0x11].iter().cycle().take(data_words(version) - words.len()) {
        words.push(*filler);
    }
    words
}

/// Splits the words into blocks, adds the check words and weaves the blocks together.
fn weave(data: &[u8], version: usize) -> Vec<u8> {
    let (blocks, check) = (BLOCKS[version - 1], CHECK[version - 1]);
    let total = raw_modules(version) / 8;
    let short = blocks - total % blocks;
    let short_data = total / blocks - check;
    let mut rest = data;
    let parts: Vec<(&[u8], Vec<u8>)> = (0..blocks)
        .map(|i| {
            let (block, left) = rest.split_at(short_data + usize::from(i >= short));
            rest = left;
            (block, check_words(block, check))
        })
        .collect();
    let mut out = Vec::with_capacity(total);
    for i in 0..=short_data {
        out.extend(parts.iter().filter_map(|(d, _)| d.get(i)));
    }
    for i in 0..check {
        out.extend(parts.iter().map(|(_, c)| c[i]));
    }
    out
}

struct Grid {
    size: usize,
    dark: Vec<bool>,
    fixed: Vec<bool>,
}

impl Grid {
    fn set(&mut self, x: usize, y: usize, dark: bool) {
        self.dark[y * self.size + x] = dark;
        self.fixed[y * self.size + x] = true;
    }

    /// A square of rings, centred on (x, y): `lit` says which distances are dark.
    fn rings(&mut self, x: usize, y: usize, reach: isize, lit: impl Fn(isize) -> bool) {
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (xx, yy) = (x as isize + dx, y as isize + dy);
                if (0..self.size as isize).contains(&xx) && (0..self.size as isize).contains(&yy) {
                    self.set(xx as usize, yy as usize, lit(dx.abs().max(dy.abs())));
                }
            }
        }
    }

    /// Which mask was used, and that this is level M, protected by its own check bits.
    fn format(&mut self, mask: u32) {
        let data = mask; // level M is 00
        let mut rest = data;
        for _ in 0..10 {
            rest = (rest << 1) ^ ((rest >> 9) * 0x537);
        }
        let bits = (data << 10 | rest) ^ 0x5412;
        let bit = |i: usize| (bits >> i) & 1 == 1;
        let size = self.size;
        for i in 0..=5 {
            self.set(8, i, bit(i));
        }
        self.set(8, 7, bit(6));
        self.set(8, 8, bit(7));
        self.set(7, 8, bit(8));
        for i in 9..15 {
            self.set(14 - i, 8, bit(i));
        }
        for i in 0..8 {
            self.set(size - 1 - i, 8, bit(i));
        }
        for i in 8..15 {
            self.set(8, size - 15 + i, bit(i));
        }
        self.set(8, size - 8, true);
    }

    fn patterns(&mut self, version: usize) {
        let size = self.size;
        for i in 0..size {
            self.set(6, i, i % 2 == 0);
            self.set(i, 6, i % 2 == 0);
        }
        for (x, y) in [(3, 3), (size - 4, 3), (3, size - 4)] {
            self.rings(x, y, 4, |d| d != 2 && d != 4);
        }
        if version >= 2 {
            let count = version / 7 + 2;
            let step = if version == 32 { 26 } else { (version * 4 + count * 2 + 1) / (count * 2 - 2) * 2 };
            let mut at: Vec<usize> = (0..count - 1).map(|i| size - 7 - i * step).collect();
            at.push(6);
            at.reverse();
            for (i, x) in at.iter().enumerate() {
                for (j, y) in at.iter().enumerate() {
                    if !((i == 0 && j == 0) || (i == 0 && j == count - 1) || (i == count - 1 && j == 0)) {
                        self.rings(*x, *y, 2, |d| d != 1);
                    }
                }
            }
        }
        self.format(0);
        if version >= 7 {
            let mut rest = version as u32;
            for _ in 0..12 {
                rest = (rest << 1) ^ ((rest >> 11) * 0x1F25);
            }
            let bits = (version as u32) << 12 | rest;
            for i in 0..18 {
                let dark = (bits >> i) & 1 == 1;
                let (a, b) = (size - 11 + i % 3, i / 3);
                self.set(a, b, dark);
                self.set(b, a, dark);
            }
        }
    }

    /// The words, in the zigzag from the bottom right.
    fn words(&mut self, words: &[u8]) {
        let size = self.size;
        let mut i = 0;
        let mut right = size as isize - 1;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            for step in 0..size {
                for j in 0..2 {
                    let x = (right - j) as usize;
                    let y = if (right + 1) & 2 == 0 { size - 1 - step } else { step };
                    if !self.fixed[y * size + x] && i < words.len() * 8 {
                        self.dark[y * size + x] = (words[i / 8] >> (7 - i % 8)) & 1 == 1;
                        i += 1;
                    }
                }
            }
            right -= 2;
        }
    }

    fn mask(&mut self, mask: u32) {
        for y in 0..self.size {
            for x in 0..self.size {
                let flip = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
                if flip && !self.fixed[y * self.size + x] {
                    self.dark[y * self.size + x] ^= true;
                }
            }
        }
    }

    /// How hard a camera would find it: long runs, solid squares and an uneven dark share.
    fn penalty(&self) -> usize {
        let size = self.size;
        let at = |x: usize, y: usize| self.dark[y * size + x];
        let mut score = 0;
        for a in 0..size {
            for across in [true, false] {
                let mut run = 1;
                for b in 1..size {
                    let same = if across { at(b, a) == at(b - 1, a) } else { at(a, b) == at(a, b - 1) };
                    run = if same { run + 1 } else { 1 };
                    score += match run {
                        5 => 3,
                        n if n > 5 => 1,
                        _ => 0,
                    };
                }
            }
        }
        for y in 0..size - 1 {
            for x in 0..size - 1 {
                if at(x, y) == at(x + 1, y) && at(x, y) == at(x, y + 1) && at(x, y) == at(x + 1, y + 1) {
                    score += 3;
                }
            }
        }
        let dark = self.dark.iter().filter(|d| **d).count();
        score + (dark * 20).abs_diff(size * size * 10) / (size * size) * 10
    }
}

/// The smallest QR code that holds the text, or None when it is too long for any.
fn encode(text: &[u8]) -> Option<Grid> {
    let version = (1..=40).find(|v| 4 + if *v <= 9 { 8 } else { 16 } + text.len() * 8 <= data_words(*v) * 8)?;
    let size = version * 4 + 17;
    let mut grid = Grid { size, dark: vec![false; size * size], fixed: vec![false; size * size] };
    grid.patterns(version);
    grid.words(&weave(&payload(text, version), version));
    let best = (0..8)
        .min_by_key(|m| {
            grid.mask(*m);
            grid.format(*m);
            let score = grid.penalty();
            grid.mask(*m); // the same mask again takes it off
            score
        })
        .unwrap_or(0);
    grid.mask(best);
    grid.format(best);
    Some(grid)
}

/* Reading a QR code out of a picture of the screen. Codes on a screen are flat and sharp, so
   there is no correction for perspective: a photo of a code at an angle is not read. */

/// Check words in each block, and the number of blocks, for levels L, M, Q and H.
const EC_CHECK: [[usize; 40]; 4] = [
    [7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    CHECK,
    [13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    [17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
];
const EC_BLOCKS: [[usize; 40]; 4] = [
    [1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25],
    BLOCKS,
    [1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68],
    [1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81],
];

fn power(mut n: usize) -> u8 {
    let mut x = 1u8;
    n %= 255;
    while n > 0 {
        x = times(x, 2);
        n -= 1;
    }
    x
}

fn inverse(x: u8) -> u8 {
    (1..=255u8).find(|y| times(x, *y) == 1).unwrap_or(0)
}

/// Reed-Solomon: repairs a block (words followed by `check` check words) in place.
fn repair(block: &mut [u8], check: usize) -> Option<()> {
    let syndromes = |b: &[u8]| -> Vec<u8> { (0..check).map(|i| b.iter().fold(0, |a, v| times(a, power(i)) ^ v)).collect() };
    let s = syndromes(block);
    if s.iter().all(|v| *v == 0) {
        return Some(());
    }
    // Berlekamp-Massey: the shortest rule the syndromes follow.
    let (mut now, mut before) = (vec![1u8], vec![1u8]);
    let (mut length, mut gap, mut last) = (0usize, 1usize, 1u8);
    for n in 0..check {
        let off = (1..=length).fold(s[n], |a, i| a ^ times(now.get(i).copied().unwrap_or(0), s[n - i]));
        if off == 0 {
            gap += 1;
            continue;
        }
        let kept = now.clone();
        let scale = times(off, inverse(last));
        now.resize(now.len().max(before.len() + gap), 0);
        for (i, v) in before.iter().enumerate() {
            now[i + gap] ^= times(scale, *v);
        }
        if 2 * length <= n {
            (length, before, last, gap) = (n + 1 - length, kept, off, 1);
        } else {
            gap += 1;
        }
    }
    if length * 2 > check {
        return None;
    }
    // Which words are wrong: those whose position satisfies the rule.
    let wrong: Vec<(usize, u8)> = (0..block.len())
        .filter_map(|at| {
            let x = power(block.len() - 1 - at);
            let back = inverse(x);
            let (sum, _) = now.iter().fold((0u8, 1u8), |(sum, p), c| (sum ^ times(*c, p), times(p, back)));
            (sum == 0).then_some((at, x))
        })
        .collect();
    if wrong.len() != length {
        return None;
    }
    // How wrong each is: solve the first `length` syndromes.
    let n = wrong.len();
    let mut table: Vec<Vec<u8>> = (0..n)
        .map(|row| {
            let mut line: Vec<u8> = wrong.iter().map(|(_, x)| (0..row).fold(1, |a, _| times(a, *x))).collect();
            line.push(s[row]);
            line
        })
        .collect();
    for col in 0..n {
        let pivot = (col..n).find(|r| table[*r][col] != 0)?;
        table.swap(col, pivot);
        let scale = inverse(table[col][col]);
        table[col].iter_mut().for_each(|v| *v = times(*v, scale));
        let top = table[col].clone();
        for (r, line) in table.iter_mut().enumerate() {
            let f = line[col];
            if r != col && f != 0 {
                line.iter_mut().zip(&top).for_each(|(v, t)| *v ^= times(*t, f));
            }
        }
    }
    for (i, (at, _)) in wrong.iter().enumerate() {
        block[*at] ^= table[i][n];
    }
    syndromes(block).iter().all(|v| *v == 0).then_some(())
}

/// The words of the data, from the data words: numbers, letters and bytes.
fn words_of(data: &[u8], version: usize) -> Option<String> {
    const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
    let mut at = 0usize;
    let mut take = |n: usize| -> Option<usize> {
        if at + n > data.len() * 8 {
            return None;
        }
        let v = (at..at + n).fold(0, |a, i| a << 1 | usize::from((data[i / 8] >> (7 - i % 8)) & 1));
        at += n;
        Some(v)
    };
    let group = if version <= 9 { 0 } else if version <= 26 { 1 } else { 2 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        match take(4).unwrap_or(0) {
            0 => break,
            0b0001 => {
                let mut left = take([10, 12, 14][group])?;
                while left > 0 {
                    let n = left.min(3);
                    let v = take([4, 7, 10][n - 1])?;
                    out.extend(format!("{v:0n$}").bytes());
                    left -= n;
                }
            }
            0b0010 => {
                let mut left = take([9, 11, 13][group])?;
                while left >= 2 {
                    let v = take(11)?;
                    out.push(*ALNUM.get(v / 45)?);
                    out.push(ALNUM[v % 45]);
                    left -= 2;
                }
                if left == 1 {
                    out.push(*ALNUM.get(take(6)?)?);
                }
            }
            0b0100 => {
                for _ in 0..take([8, 16, 16][group])? {
                    out.push(take(8)? as u8);
                }
            }
            // Which alphabet follows: what is read is taken as UTF-8 anyway.
            0b0111 => {
                let first = take(8)?;
                if first & 0x80 != 0 {
                    take(if first & 0xC0 == 0x80 { 8 } else { 16 })?;
                }
            }
            0b0011 => {
                take(16)?;
            }
            0b0101 => {}
            0b1001 => {
                take(8)?;
            }
            _ => return None,
        }
    }
    (!out.is_empty()).then(|| String::from_utf8_lossy(&out).into_owned())
}

/// Reads the code from its squares (dark or not), `size` to a side.
fn decode(size: usize, dark: &[bool]) -> Option<String> {
    let version = (size.checked_sub(17)?) / 4;
    if !(1..=40).contains(&version) || size != version * 4 + 17 {
        return None;
    }
    let at = |x: usize, y: usize| dark[y * size + x];
    // The level and mask are written twice beside the corner squares.
    let first: Vec<(usize, usize)> = (0..15).map(|i| match i { 0..=5 => (8, i), 6 => (8, 7), 7 => (8, 8), 8 => (7, 8), _ => (14 - i, 8) }).collect();
    let second: Vec<(usize, usize)> = (0..15).map(|i| if i < 8 { (size - 1 - i, 8) } else { (8, size - 15 + i) }).collect();
    let read: Vec<u32> = [first, second].iter().map(|places| places.iter().enumerate().fold(0, |a, (i, (x, y))| a | u32::from(at(*x, *y)) << i)).collect();
    let (wrong, data) = (0..32u32)
        .map(|data| {
            let mut rest = data;
            for _ in 0..10 {
                rest = (rest << 1) ^ ((rest >> 9) * 0x537);
            }
            let bits = (data << 10 | rest) ^ 0x5412;
            (read.iter().map(|r| (r ^ bits).count_ones()).min().unwrap_or(15), data)
        })
        .min()?;
    if wrong > 3 {
        return None;
    }
    // The two level bits as written: 01 L, 00 M, 11 Q, 10 H.
    let level = [1usize, 0, 3, 2][(data >> 3) as usize];
    let mask = data & 7;

    let mut grid = Grid { size, dark: vec![false; size * size], fixed: vec![false; size * size] };
    grid.patterns(version);
    grid.dark.copy_from_slice(dark);
    grid.mask(mask);
    let total = raw_modules(version) / 8;
    let mut words = vec![0u8; total];
    let mut i = 0;
    let mut right = size as isize - 1;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        for step in 0..size {
            for j in 0..2 {
                let x = (right - j) as usize;
                let y = if (right + 1) & 2 == 0 { size - 1 - step } else { step };
                if !grid.fixed[y * size + x] && i < total * 8 {
                    words[i / 8] |= u8::from(grid.dark[y * size + x]) << (7 - i % 8);
                    i += 1;
                }
            }
        }
        right -= 2;
    }

    // Unweave the blocks, repair each, and put the data words back in order.
    let (blocks, check) = (EC_BLOCKS[level][version - 1], EC_CHECK[level][version - 1]);
    let short = blocks - total % blocks;
    let short_data = total / blocks - check;
    let mut parts: Vec<Vec<u8>> = vec![Vec::new(); blocks];
    let mut next = words.into_iter();
    for i in 0..=short_data {
        for (b, part) in parts.iter_mut().enumerate() {
            if i < short_data + usize::from(b >= short) {
                part.push(next.next()?);
            }
        }
    }
    for _ in 0..check {
        for part in &mut parts {
            part.push(next.next()?);
        }
    }
    let mut out = Vec::new();
    for part in &mut parts {
        repair(part, check)?;
        out.extend_from_slice(&part[..part.len() - check]);
    }
    words_of(&out, version)
}

/// The five stripes through the middle of a corner square are 1, 1, 3, 1, 1 wide.
fn finder(runs: &[usize]) -> Option<f64> {
    let unit = runs.iter().sum::<usize>() as f64 / 7.0;
    let fits = runs.iter().zip([1.0, 1.0, 3.0, 1.0, 1.0]).all(|(r, want)| (*r as f64 - want * unit).abs() <= unit * if want > 1.0 { 1.2 } else { 0.6 });
    (unit >= 1.0 && fits).then_some(unit)
}

/// Checks the stripes along a line through `(x, y)`, and gives the true middle along it.
fn across(dark: &[bool], w: usize, h: usize, x: usize, y: usize, down: bool) -> Option<(f64, f64)> {
    let (at, end) = if down { (y, h) } else { (x, w) };
    let get = |i: usize| if down { dark[i * w + x] } else { dark[y * w + i] };
    if !get(at) {
        return None;
    }
    let mut runs = [0usize; 5];
    let (mut i, mut start) = (at as isize, at);
    for (slot, colour) in [(2, true), (1, false), (0, true)] {
        while i >= 0 && get(i as usize) == colour {
            runs[slot] += 1;
            if slot == 2 {
                start = i as usize;
            }
            i -= 1;
        }
    }
    let mut i = at + 1;
    for (slot, colour) in [(2, true), (3, false), (4, true)] {
        while i < end && get(i) == colour {
            runs[slot] += 1;
            i += 1;
        }
    }
    let unit = finder(&runs)?;
    Some((start as f64 + runs[2] as f64 / 2.0, unit))
}

/// The corner squares of codes in the picture: middle and width of one small square.
fn corners(dark: &[bool], w: usize, h: usize) -> Vec<(f64, f64, f64)> {
    let mut found: Vec<(f64, f64, f64, u32)> = Vec::new();
    for y in 0..h {
        let line = &dark[y * w..(y + 1) * w];
        // The row as stripes: (colour, where it starts, how long).
        let mut runs: Vec<(bool, usize, usize)> = Vec::new();
        for (x, d) in line.iter().enumerate() {
            match runs.last_mut() {
                Some(r) if r.0 == *d => r.2 += 1,
                _ => runs.push((*d, x, 1)),
            }
        }
        for five in runs.windows(5) {
            if !five[0].0 || finder(&five.iter().map(|r| r.2).collect::<Vec<_>>()).is_none() {
                continue;
            }
            let middle = five[2].1 + five[2].2 / 2;
            let Some((cy, _)) = across(dark, w, h, middle, y, true) else { continue };
            let Some((cx, unit)) = across(dark, w, h, middle, cy as usize, false) else { continue };
            match found.iter_mut().find(|c| (c.0 - cx).abs() < c.2 * 4.0 && (c.1 - cy).abs() < c.2 * 4.0) {
                Some(c) => {
                    let n = f64::from(c.3);
                    *c = ((c.0 * n + cx) / (n + 1.0), (c.1 * n + cy) / (n + 1.0), (c.2 * n + unit) / (n + 1.0), c.3 + 1);
                }
                None => found.push((cx, cy, unit, 1)),
            }
        }
    }
    found.sort_by(|a, b| b.3.cmp(&a.3));
    found.truncate(12);
    found.into_iter().map(|c| (c.0, c.1, c.2)).collect()
}

fn read_dark(dark: &[bool], w: usize, h: usize) -> Option<String> {
    let marks = corners(dark, w, h);
    for (a, corner) in marks.iter().enumerate() {
        for (b, right) in marks.iter().enumerate() {
            for (c, low) in marks.iter().enumerate() {
                if a == b || a == c || b == c {
                    continue;
                }
                let (ux, uy) = (right.0 - corner.0, right.1 - corner.1);
                let (vx, vy) = (low.0 - corner.0, low.1 - corner.1);
                let (u, v) = (ux.hypot(uy), vx.hypot(vy));
                // Two sides of the same length, square to each other, turning the right way.
                if (u - v).abs() > u * 0.08 || (ux * vx + uy * vy).abs() > u * v * 0.08 || ux * vy - uy * vx <= 0.0 {
                    continue;
                }
                let unit = (corner.2 + right.2 + low.2) / 3.0;
                let guess = ((u / unit + 7.0 - 17.0) / 4.0).round() as i64;
                for version in [guess, guess - 1, guess + 1] {
                    if !(1..=40).contains(&version) {
                        continue;
                    }
                    let size = version as usize * 4 + 17;
                    let span = (size - 7) as f64;
                    let mut grid = Vec::with_capacity(size * size);
                    for j in 0..size {
                        for i in 0..size {
                            let (s, t) = ((i as f64 - 3.0) / span, (j as f64 - 3.0) / span);
                            let x = corner.0 + s * ux + t * vx;
                            let y = corner.1 + s * uy + t * vy;
                            let inside = x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < h;
                            grid.push(inside && dark[y as usize * w + x as usize]);
                        }
                    }
                    if let Some(text) = decode(size, &grid) {
                        return Some(text);
                    }
                }
            }
        }
    }
    None
}

/// What a QR code in the picture says, if there is one. `gray` is one brightness per pixel.
pub fn read(gray: &[u8], w: usize, h: usize) -> Option<String> {
    if w < 21 || h < 21 || gray.len() < w * h {
        return None;
    }
    let (low, high) = gray.iter().fold((255u8, 0u8), |(l, hi), v| (l.min(*v), hi.max(*v)));
    if high - low < 60 {
        return None;
    }
    let middle = ((u16::from(low) + u16::from(high)) / 2) as u8;
    let mut dark: Vec<bool> = gray[..w * h].iter().map(|v| *v < middle).collect();
    if let Some(text) = read_dark(&dark, w, h) {
        return Some(text);
    }
    // A light code on a dark page.
    dark.iter_mut().for_each(|d| *d = !*d);
    read_dark(&dark, w, h)
}

/// The code as a picture, black on white with the quiet border cameras need.
pub fn svg(text: &str) -> Option<String> {
    let grid = encode(text.as_bytes())?;
    let mut path = String::new();
    for y in 0..grid.size {
        for x in 0..grid.size {
            if grid.dark[y * grid.size + x] {
                path.push_str(&format!("M{} {}h1v1h-1z", x + 4, y + 4));
            }
        }
    }
    let side = grid.size + 8;
    Some(format!("<svg viewBox='0 0 {side} {side}' shape-rendering='crispEdges'><rect width='{side}' height='{side}' fill='#fff'/><path d='{path}' fill='#000'/></svg>"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of the code, `scale` pixels to a square, turned a quarter `turns` times.
    fn picture(grid: &Grid, scale: usize, turns: usize) -> (Vec<u8>, usize) {
        let side = (grid.size + 8) * scale;
        let mut out = vec![255u8; side * side];
        for y in 0..grid.size * scale {
            for x in 0..grid.size * scale {
                if grid.dark[y / scale * grid.size + x / scale] {
                    let (mut px, mut py) = (x + 4 * scale, y + 4 * scale);
                    for _ in 0..turns {
                        (px, py) = (side - 1 - py, px);
                    }
                    out[py * side + px] = 0;
                }
            }
        }
        (out, side)
    }

    #[test]
    fn codes_in_a_picture_are_read_back() {
        for (text, scale, turns) in [("https://a.io", 3, 0), ("https://example.com/some/longer/path?x=1", 5, 1), (&"long text ".repeat(40), 2, 2), ("WIFI:S:home;T:WPA;P:secret;;", 4, 3)] {
            let (p, side) = picture(&encode(text.as_bytes()).unwrap(), scale, turns);
            assert_eq!(read(&p, side, side).as_deref(), Some(text), "{scale} {turns}");
            // Light on dark too.
            let flipped: Vec<u8> = p.iter().map(|v| 255 - v).collect();
            assert_eq!(read(&flipped, side, side).as_deref(), Some(text));
        }
        assert_eq!(read(&vec![255; 10_000], 100, 100), None);
    }

    #[test]
    fn a_damaged_code_is_repaired() {
        let text = "https://example.com/damaged";
        let mut grid = encode(text.as_bytes()).unwrap();
        // A logo in the middle, as many codes have.
        let mid = grid.size / 2;
        for y in mid - 2..=mid + 2 {
            for x in mid - 2..=mid + 2 {
                grid.dark[y * grid.size + x] = false;
            }
        }
        let (p, side) = picture(&grid, 4, 0);
        assert_eq!(read(&p, side, side).as_deref(), Some(text));
        let mut block: Vec<u8> = vec![32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17, 196, 35, 39, 119, 235, 215, 231, 226, 93, 23];
        let good = block.clone();
        for at in [0, 7, 13, 20, 25] {
            block[at] ^= 0x5A;
        }
        assert_eq!(repair(&mut block, 10), Some(()));
        assert_eq!(block, good);
    }

    /// The published number of data words at the other levels: checks their tables.
    #[test]
    fn the_other_levels_match_the_standard() {
        let words = |level: usize, v: usize| raw_modules(v) / 8 - EC_CHECK[level][v - 1] * EC_BLOCKS[level][v - 1];
        for (v, l, q, h) in [(1, 19, 13, 9), (10, 274, 154, 122), (20, 861, 485, 385), (27, 1468, 808, 628), (40, 2956, 1666, 1276)] {
            assert_eq!((words(0, v), words(2, v), words(3, v)), (l, q, h), "size {v}");
        }
    }

    /// The published number of data words for every size at level M: checks both tables.
    #[test]
    fn capacities_match_the_standard() {
        let published = [16, 28, 44, 64, 86, 108, 124, 154, 182, 216, 254, 290, 334, 365, 415, 453, 507, 563, 627, 669, 714, 782, 860, 914, 1000, 1062, 1128, 1193, 1267, 1373, 1455, 1541, 1631, 1725, 1812, 1914, 1992, 2102, 2216, 2334];
        for (i, words) in published.iter().enumerate() {
            assert_eq!(data_words(i + 1), *words, "size {}", i + 1);
        }
    }

    /// The worked example every QR tutorial uses ("HELLO WORLD", size 1, level M).
    #[test]
    fn check_words_match_a_published_example() {
        let data = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
        assert_eq!(check_words(&data, 10), [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
    }

    #[test]
    fn sizes_grow_with_the_text() {
        assert_eq!(encode(b"https://a.io").unwrap().size, 21);
        assert_eq!(encode(&[b'a'; 200]).unwrap().size, 57);
        assert!(encode(&[b'a'; 3000]).is_none());
    }
}
