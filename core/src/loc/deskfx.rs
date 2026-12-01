//! Xử lý tiếng của Bàn chỉnh âm, chạy ngay trên máy (Rust thuần): EQ, nén, độ gắt (bão hoà), khử xì, không gian
//! (vang), và các phép sửa chỉ trong một đoạn của câu (to nhỏ, cao độ, nhanh chậm, ghép đoạn đọc lại) có chồng mép
//! để không nghe thấy chỗ nối. Thêm dò mốc thời gian của từng chữ khi không có server nghe lại.

use super::recfx::{self, Biquad};

/// Độ dài chồng mép khi sửa một đoạn (giây)
pub const XFADE: f64 = 0.015;

fn db(v: f32) -> f32 {
    10f32.powf(v / 20.0)
}

/// Lọc ù dưới `low_cut` Hz, tăng hoặc giảm vùng rõ tiếng 2–4 kHz `presence` dB
pub fn eq(x: &[f32], rate: u32, low_cut: f32, presence: f32) -> Vec<f32> {
    let y = if low_cut > 20.0 { Biquad::highpass(rate, low_cut as f64).run(x) } else { x.to_vec() };
    if presence.abs() < 0.1 {
        return y;
    }
    Biquad::peaking(rate, 3000.0, 0.9, presence as f64).run(&y)
}

/// Bộ nén: trên ngưỡng `thr` dB thì giảm theo tỉ lệ `ratio`, bù lại một nửa phần đã giảm
pub fn compress(x: &[f32], rate: u32, ratio: f32, thr: f32) -> Vec<f32> {
    if ratio <= 1.01 {
        return x.to_vec();
    }
    let att = (-1.0 / (0.005 * rate as f32)).exp();
    let rel = (-1.0 / (0.08 * rate as f32)).exp();
    let makeup = db(-thr * (1.0 - 1.0 / ratio) * 0.5);
    let mut env = 0f32;
    x.iter()
        .map(|&v| {
            let a = v.abs();
            env = if a > env { att * env + (1.0 - att) * a } else { rel * env + (1.0 - rel) * a };
            let lvl = 20.0 * env.max(1e-6).log10();
            let over = lvl - thr;
            let g = if over > 0.0 { db(-over * (1.0 - 1.0 / ratio)) } else { 1.0 };
            v * g * makeup
        })
        .collect()
}

/// Độ gắt, khàn: bão hoà mềm. `drive` 0–100 độ gắt, `tone` 0 (ấm, tối) – 100 (sáng, rít), `mix` 0–100 phần trộn.
pub fn grit(x: &[f32], rate: u32, drive: u8, tone: u8, mix: u8) -> Vec<f32> {
    if drive == 0 || mix == 0 {
        return x.to_vec();
    }
    let k = 1.0 + drive as f32 * 0.25;
    let norm = 1.0 / k.tanh();
    let wet: Vec<f32> = x.iter().map(|&v| (v * k).tanh() * norm * 0.8).collect();
    let wet = Biquad::lowpass(rate, 2500.0 + tone as f64 * 95.0).run(&wet);
    let m = mix as f32 / 100.0;
    x.iter().zip(&wet).map(|(a, b)| a * (1.0 - m) + b * m).collect()
}

/// Khử xì: giảm tiếng "x", "s" chói (vùng trên 5 kHz) khi nó nổi lên quá phần còn lại. `amount` 0–100.
pub fn deess(x: &[f32], rate: u32, amount: u8) -> Vec<f32> {
    if amount == 0 || rate < 16000 {
        return x.to_vec();
    }
    let hi = Biquad::highpass(rate, 5000.0).run(x);
    let hi = Biquad::highpass(rate, 5000.0).run(&hi);
    let a = (-1.0 / (0.002 * rate as f32)).exp();
    let r = (-1.0 / (0.05 * rate as f32)).exp();
    let (mut eh, mut ex) = (0f32, 0f32);
    let max_cut = amount as f32 / 100.0 * 0.8;
    x.iter()
        .zip(&hi)
        .map(|(&v, &h)| {
            let (ah, ax) = (h.abs(), v.abs());
            eh = if ah > eh { a * eh + (1.0 - a) * ah } else { r * eh + (1.0 - r) * ah };
            ex = if ax > ex { a * ex + (1.0 - a) * ax } else { r * ex + (1.0 - r) * ax };
            // Phần cao chiếm trên nửa tiếng thì giảm phần cao
            let share = if ex > 1e-5 { eh / ex } else { 0.0 };
            let cut = ((share - 0.45) / 0.4).clamp(0.0, 1.0) * max_cut;
            v - h * cut
        })
        .collect()
}

/// Các phòng của hiệu ứng không gian: (mã, tên, thời gian vang (giây), độ tối)
pub const ROOMS: [(&str, &str, f32, f32); 5] = [
    ("room", "Phòng nhỏ", 0.35, 0.35),
    ("hall", "Sảnh lớn", 1.6, 0.3),
    ("cave", "Hang đá", 2.4, 0.15),
    ("outdoor", "Núi đá ngoài trời", 0.9, 0.55),
    ("radio", "Bộ đàm", 0.0, 0.0),
];

/// Không gian: vang kiểu Freeverb (8 lọc lược song song + 4 lọc thông tất nối tiếp). `mix` 0–100.
/// Tiếng dài thêm phần đuôi vang. "radio" là bộ đàm (lọc dải hẹp và bão hoà nhẹ), không vang.
pub fn space(x: &[f32], rate: u32, room: &str, mix: u8) -> Vec<f32> {
    let Some(r) = ROOMS.iter().find(|r| r.0 == room) else { return x.to_vec() };
    if mix == 0 {
        return x.to_vec();
    }
    let m = mix as f32 / 100.0;
    if r.0 == "radio" {
        let y = Biquad::highpass(rate, 400.0).run(x);
        let y = Biquad::lowpass(rate, 3200.0).run(&Biquad::highpass(rate, 400.0).run(&y));
        let y = grit(&y, rate, 40, 60, 100);
        return x.iter().zip(&y).map(|(a, b)| a * (1.0 - m) + b * m).collect();
    }
    let sc = rate as f32 / 44100.0;
    let tail = (r.2 * rate as f32) as usize;
    let len = x.len() + tail;
    let input: Vec<f32> = x.iter().copied().chain(std::iter::repeat_n(0.0, tail)).collect();
    // Hệ số hồi tiếp để vang tắt 60 dB sau r.2 giây
    let combs = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
    let mut wet = vec![0f32; len];
    for &d in &combs {
        let d = ((d as f32) * sc).max(1.0) as usize;
        let fb = 10f32.powf(-3.0 * d as f32 / (r.2 * rate as f32));
        let damp = r.3;
        let mut buf = vec![0f32; d];
        let (mut k, mut lp) = (0usize, 0f32);
        for (i, w) in wet.iter_mut().enumerate() {
            let out = buf[k];
            lp = out * (1.0 - damp) + lp * damp;
            buf[k] = input[i] + lp * fb;
            *w += out / combs.len() as f32;
            k = (k + 1) % d;
        }
    }
    for &d in &[556, 441, 341, 225] {
        let d = ((d as f32) * sc).max(1.0) as usize;
        let mut buf = vec![0f32; d];
        let mut k = 0usize;
        for w in wet.iter_mut() {
            let b = buf[k];
            let out = -*w + b;
            buf[k] = *w + b * 0.5;
            *w = out;
            k = (k + 1) % d;
        }
    }
    let lift = 2.5;
    input.iter().zip(&wet).map(|(a, w)| a + w * m * lift).collect()
}

fn ms_to(rate: u32, ms: u32) -> usize {
    (ms as u64 * rate as u64 / 1000) as usize
}

/// Thay đoạn [a, b) (mẫu) của `x` bằng `seg`, chồng mép `xf` mẫu ở hai đầu. `seg` phải bắt đầu bằng phần ứng với
/// x[a-xf..a] và kết thúc bằng phần ứng với x[b..b+xf] (đã biến đổi), như `around` trả.
pub fn replace(x: &[f32], a: usize, b: usize, seg: &[f32], xf: usize) -> Vec<f32> {
    let (a, b) = (a.min(x.len()), b.min(x.len()).max(a.min(x.len())));
    let (fa, fb) = (xf.min(a).min(seg.len() / 2), xf.min(x.len() - b).min(seg.len() / 2));
    let mut out = Vec::with_capacity(x.len() + seg.len());
    out.extend_from_slice(&x[..a - fa]);
    for k in 0..fa {
        let t = (k as f32 + 0.5) / fa as f32;
        let (gi, go) = ((t * std::f32::consts::FRAC_PI_2).sin(), (t * std::f32::consts::FRAC_PI_2).cos());
        out.push(x[a - fa + k] * go + seg[k] * gi);
    }
    out.extend_from_slice(&seg[fa..seg.len() - fb]);
    for k in 0..fb {
        let t = (k as f32 + 0.5) / fb as f32;
        let (gi, go) = ((t * std::f32::consts::FRAC_PI_2).sin(), (t * std::f32::consts::FRAC_PI_2).cos());
        out.push(seg[seg.len() - fb + k] * go + x[b + k] * gi);
    }
    out.extend_from_slice(&x[b + fb..]);
    out
}

/// Phần x[a-xf .. b+xf] (kể cả mép) để biến đổi rồi đưa vào `replace`
pub fn around(x: &[f32], a: usize, b: usize, xf: usize) -> Vec<f32> {
    let (a, b) = (a.min(x.len()), b.min(x.len()));
    x[a.saturating_sub(xf)..(b + xf).min(x.len())].to_vec()
}

/// Một phép sửa trong một đoạn
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Touch {
    pub gain: f32,
    pub pitch: f32,
    /// > 1 là đọc nhanh hơn
    pub speed: f32,
}

/// Sửa đoạn [a_ms, b_ms): to nhỏ, cao độ, nhanh chậm; hoặc thay bằng `phrase` (tiếng đọc lại đoạn đó, đã cùng tần số
/// mẫu) rồi mới sửa. `fit`: co giãn đoạn đọc lại cho vừa chỗ cũ (trong khoảng 0,6–1,6 lần).
pub fn touch(x: &[f32], rate: u32, a_ms: u32, b_ms: u32, t: Touch, phrase: Option<&[f32]>, fit: bool) -> Vec<f32> {
    let (a, b) = (ms_to(rate, a_ms).min(x.len()), ms_to(rate, b_ms).min(x.len()));
    if b <= a {
        return x.to_vec();
    }
    let xf = (XFADE * rate as f64) as usize;
    let (pre, post) = (xf.min(a), xf.min(x.len() - b));
    let seg = match phrase {
        Some(p) => {
            let p = recfx::trim(p, rate);
            // Cùng độ lớn với đoạn cũ
            let rms = |v: &[f32]| (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt();
            let (old, new) = (rms(&x[a..b]), rms(&p));
            let p: Vec<f32> = if new > 1e-5 && old > 1e-5 { p.iter().map(|s| s * (old / new).clamp(0.25, 4.0)).collect() } else { p };
            let p = if fit && !p.is_empty() { recfx::stretch(&p, rate, ((b - a) as f64 / p.len() as f64).clamp(0.6, 1.6)) } else { p };
            // Mép: phần đầu và cuối của đoạn mới chồng lên tiếng cũ ngay trước và sau đoạn
            let mut s = Vec::with_capacity(p.len() + pre + post);
            s.extend(x[a - pre..a].iter().map(|v| v * 0.0));
            s.extend_from_slice(&p);
            s.extend(x[b..b + post].iter().map(|v| v * 0.0));
            s
        }
        None => around(x, a, b, xf),
    };
    let mut seg = seg;
    if t.pitch.abs() >= 0.05 {
        seg = recfx::pitch_shift(&seg, rate, t.pitch);
    }
    if t.speed > 0.0 && (t.speed - 1.0).abs() >= 0.01 {
        seg = recfx::stretch(&seg, rate, 1.0 / t.speed as f64);
    }
    if t.gain.abs() >= 0.05 {
        let g = db(t.gain);
        seg.iter_mut().for_each(|v| *v *= g);
    }
    replace(x, a, b, &seg, xf)
}

/// Mốc thời gian (ms) của từng chữ khi không có máy nghe lại: tìm các quãng có tiếng, chia theo độ dài chữ (dấu phẩy,
/// chấm thì tính thêm chỗ ngừng), rồi kéo mỗi mốc về chỗ tiếng nhỏ nhất gần đó.
pub fn align(x: &[f32], rate: u32, words: &[String]) -> Vec<(u32, u32)> {
    if words.is_empty() || x.is_empty() {
        return vec![];
    }
    let (n, rms) = recfx::frame_rms(x, rate);
    let ms_per = n as f64 * 1000.0 / rate as f64;
    let peak = rms.iter().cloned().fold(0f32, f32::max);
    let floor = (recfx::percentile(&rms, 0.1) * 3.0).max(peak * 0.04);
    let voiced: Vec<bool> = rms.iter().map(|&v| v > floor).collect();
    let first = voiced.iter().position(|&v| v).unwrap_or(0);
    let last = voiced.iter().rposition(|&v| v).map_or(rms.len(), |k| k + 1);
    // Trọng số: số chữ cái của chữ, cộng chỗ ngừng sau dấu câu
    let w: Vec<f64> = words.iter().map(|s| s.chars().filter(|c| c.is_alphanumeric()).count().max(1) as f64 + 1.0).collect();
    let gap: Vec<f64> = words.iter().map(|s| if s.ends_with([',', ';', ':']) { 3.0 } else if s.ends_with(['.', '!', '?', '…']) { 5.0 } else { 0.0 }).collect();
    let total: f64 = w.iter().sum::<f64>() + gap.iter().sum::<f64>() - gap.last().copied().unwrap_or(0.0);
    let span = (last - first).max(1) as f64;
    let mut out = Vec::with_capacity(words.len());
    let mut at = 0f64;
    let snap = |f: f64| -> usize {
        // Về khung nhỏ tiếng nhất trong ±6 khung (60 ms)
        let c = f.round() as isize;
        let (lo, hi) = ((c - 6).max(first as isize), (c + 6).min(last as isize - 1));
        if lo > hi {
            return c.clamp(0, rms.len() as isize) as usize;
        }
        (lo..=hi).min_by(|&p, &q| rms[p as usize].total_cmp(&rms[q as usize]).then((p - c).abs().cmp(&(q - c).abs()))).unwrap_or(c) as usize
    };
    let mut prev_end = first;
    for (k, ww) in w.iter().enumerate() {
        let s = if k == 0 { first } else { snap(first as f64 + at / total * span).max(prev_end) };
        at += ww;
        let e = if k + 1 == words.len() { last } else { snap(first as f64 + at / total * span).max(s + 1) };
        // Chỗ ngừng sau dấu câu: bỏ phần lặng cuối chữ
        let mut e2 = e;
        if gap[k] > 0.0 {
            while e2 > s + 1 && !voiced[e2 - 1] {
                e2 -= 1;
            }
        }
        out.push(((s as f64 * ms_per) as u32, (e2 as f64 * ms_per) as u32));
        at += if k + 1 < words.len() { gap[k] } else { 0.0 };
        prev_end = e;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, ms: u32, hz: f32, amp: f32) -> Vec<f32> {
        (0..ms_to(rate, ms)).map(|i| (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * amp).collect()
    }

    #[test]
    fn touch_changes_only_the_range() {
        let rate = 16000;
        let x = tone(rate, 1000, 220.0, 0.3);
        let y = touch(&x, rate, 400, 600, Touch { gain: 6.0, pitch: 0.0, speed: 1.0 }, None, false);
        assert_eq!(y.len(), x.len());
        let r = |v: &[f32]| (v.iter().map(|s| s * s).sum::<f32>() / v.len() as f32).sqrt();
        let (a, b) = (ms_to(rate, 450), ms_to(rate, 550));
        assert!((r(&y[a..b]) / r(&x[a..b]) - 2.0).abs() < 0.05);
        assert!((r(&y[..ms_to(rate, 300)]) - r(&x[..ms_to(rate, 300)])).abs() < 1e-4);
        assert!((r(&y[ms_to(rate, 700)..]) - r(&x[ms_to(rate, 700)..])).abs() < 1e-4);
        // Nhanh hơn 25% trong đoạn 200 ms: ngắn đi khoảng 40 ms
        let z = touch(&x, rate, 400, 600, Touch { gain: 0.0, pitch: 0.0, speed: 1.25 }, None, false);
        let d = x.len() as i64 - z.len() as i64;
        assert!((d - ms_to(rate, 46) as i64).abs() < ms_to(rate, 8) as i64, "ngắn đi {d}");
    }

    #[test]
    fn splice_puts_new_phrase_in() {
        let rate = 16000;
        let x = tone(rate, 1000, 220.0, 0.3);
        let p = tone(rate, 300, 440.0, 0.3);
        let y = touch(&x, rate, 400, 600, Touch::default(), Some(&p), false);
        assert!((y.len() as i64 - ms_to(rate, 1100) as i64).abs() < ms_to(rate, 5) as i64);
        let y = touch(&x, rate, 400, 600, Touch::default(), Some(&p), true);
        assert!((y.len() as i64 - x.len() as i64).abs() < ms_to(rate, 5) as i64);
    }

    #[test]
    fn effects_keep_signal_finite() {
        let rate = 22050;
        let x = tone(rate, 500, 180.0, 0.5);
        for y in [eq(&x, rate, 90.0, 4.0), compress(&x, rate, 4.0, -18.0), grit(&x, rate, 60, 50, 75), deess(&x, rate, 60), space(&x, rate, "hall", 30), space(&x, rate, "radio", 100)] {
            assert!(y.iter().all(|v| v.is_finite()) && y.len() >= x.len());
        }
        assert!(space(&x, rate, "hall", 30).len() > x.len());
    }

    #[test]
    fn aligns_words_to_voiced_parts() {
        let rate = 16000;
        // "Lên hết đi," (tiếng 0,1–0,7 s) rồi lặng 0,3 s, "nhanh lên!" (1,0–1,5 s)
        let mut x = vec![0f32; ms_to(rate, 100)];
        x.extend(tone(rate, 600, 200.0, 0.4));
        x.extend(vec![0f32; ms_to(rate, 300)]);
        x.extend(tone(rate, 500, 200.0, 0.4));
        x.extend(vec![0f32; ms_to(rate, 100)]);
        let words: Vec<String> = ["Lên", "hết", "đi,", "nhanh", "lên!"].iter().map(|s| s.to_string()).collect();
        let t = align(&x, rate, &words);
        assert_eq!(t.len(), 5);
        assert!(t[0].0 >= 90 && t[0].0 <= 110, "{t:?}");
        assert!(t[2].1 <= 720 && t[2].1 >= 600, "{t:?}");
        assert!(t[3].0 >= 900 && t[3].0 <= 1060, "{t:?}");
        assert!(t[4].1 >= 1450 && t[4].1 <= 1510, "{t:?}");
        assert!(t.windows(2).all(|w| w[0].1 <= w[1].0 + 1));
    }
}
