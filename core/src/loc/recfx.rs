//! Xử lý bản thu của Phòng thu, viết thuần Rust để chạy ngay trên máy người làm:
//! lọc tiếng ù (high-pass), lọc ồn phòng (trừ phổ), cắt khoảng lặng đầu cuối, co giãn độ dài giữ cao độ (WSOLA),
//! cân âm lượng theo LUFS (ITU-R BS.1770: lọc K, cổng tuyệt đối và tương đối) kèm chặn đỉnh, và mã hoá MP3.
//!
//! Mẫu tiếng là `f32` một kênh trong khoảng [-1, 1].

use rustfft::{num_complex::Complex, FftPlanner};

/// Mức âm lượng chuẩn của tiếng lồng (LUFS), giống mức thường dùng cho thoại trong game và podcast
pub const TARGET_LUFS: f64 = -16.0;
/// Đỉnh tối đa sau khi cân âm lượng (dBFS)
pub const PEAK_DB: f64 = -1.0;
/// Co giãn tối đa khi khớp độ dài tiếng gốc
pub const FIT_MAX: f64 = 0.15;

pub fn from_i16(x: &[i16]) -> Vec<f32> {
    x.iter().map(|&v| v as f32 / 32768.0).collect()
}

pub fn to_i16(x: &[f32]) -> Vec<i16> {
    x.iter().map(|&v| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16).collect()
}

/// Bộ lọc bậc hai (biquad), dạng chuẩn hoá a0 = 1
#[derive(Clone, Copy)]
pub(crate) struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

impl Biquad {
    /// Lọc thông thấp Butterworth bậc hai
    pub(crate) fn lowpass(rate: u32, hz: f64) -> Self {
        let w = 2.0 * std::f64::consts::PI * hz.min(rate as f64 * 0.45) / rate as f64;
        let (cw, alpha) = (w.cos(), w.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2));
        let a0 = 1.0 + alpha;
        Self { b: [(1.0 - cw) / 2.0 / a0, (1.0 - cw) / a0, (1.0 - cw) / 2.0 / a0], a: [-2.0 * cw / a0, (1.0 - alpha) / a0] }
    }

    /// Lọc chuông (tăng hoặc giảm `db` quanh `hz`, độ rộng `q`)
    pub(crate) fn peaking(rate: u32, hz: f64, q: f64, db: f64) -> Self {
        let a = 10f64.powf(db / 40.0);
        let w = 2.0 * std::f64::consts::PI * hz.min(rate as f64 * 0.45) / rate as f64;
        let (cw, alpha) = (w.cos(), w.sin() / (2.0 * q));
        let a0 = 1.0 + alpha / a;
        Self { b: [(1.0 + alpha * a) / a0, -2.0 * cw / a0, (1.0 - alpha * a) / a0], a: [-2.0 * cw / a0, (1.0 - alpha / a) / a0] }
    }

    /// Lọc thông cao Butterworth bậc hai
    pub(crate) fn highpass(rate: u32, hz: f64) -> Self {
        let w = 2.0 * std::f64::consts::PI * hz / rate as f64;
        let (cw, alpha) = (w.cos(), w.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2));
        let a0 = 1.0 + alpha;
        Self { b: [(1.0 + cw) / 2.0 / a0, -(1.0 + cw) / a0, (1.0 + cw) / 2.0 / a0], a: [-2.0 * cw / a0, (1.0 - alpha) / a0] }
    }

    /// Tầng 1 của lọc K (kệ cao +4 dB quanh 1,5 kHz), công thức theo BS.1770 cho mọi tần số mẫu
    fn k_shelf(rate: u32) -> Self {
        let (f0, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
        let k = (std::f64::consts::PI * f0 / rate as f64).tan();
        let vh = 10f64.powf(g / 20.0);
        let vb = vh.powf(0.4996667741545416);
        let a0 = 1.0 + k / q + k * k;
        Self { b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0] }
    }

    /// Tầng 2 của lọc K (thông cao khoảng 38 Hz)
    fn k_highpass(rate: u32) -> Self {
        let (f0, q) = (38.13547087602444, 0.5003270373238773);
        let k = (std::f64::consts::PI * f0 / rate as f64).tan();
        let a0 = 1.0 + k / q + k * k;
        Self { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0] }
    }

    pub(crate) fn run(&self, x: &[f32]) -> Vec<f32> {
        let (mut x1, mut x2, mut y1, mut y2) = (0f64, 0f64, 0f64, 0f64);
        x.iter()
            .map(|&v| {
                let v = v as f64;
                let y = self.b[0] * v + self.b[1] * x1 + self.b[2] * x2 - self.a[0] * y1 - self.a[1] * y2;
                (x2, x1, y2, y1) = (x1, v, y1, y);
                y as f32
            })
            .collect()
    }
}

/// Bỏ tiếng ù tần số thấp (quạt, rung bàn, gió micro) dưới `hz`
pub fn highpass(x: &[f32], rate: u32, hz: f64) -> Vec<f32> {
    Biquad::highpass(rate, hz).run(x)
}

/// Độ lớn theo LUFS (đo cả câu, có cổng). None nếu tiếng quá ngắn hoặc gần như im lặng.
pub fn lufs(x: &[f32], rate: u32) -> Option<f64> {
    let k = Biquad::k_highpass(rate).run(&Biquad::k_shelf(rate).run(x));
    let (block, step) = ((rate as f64 * 0.4) as usize, (rate as f64 * 0.1) as usize);
    if k.len() < block || step == 0 {
        return None;
    }
    let powers: Vec<f64> = (0..=(k.len() - block) / step).map(|b| k[b * step..b * step + block].iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>() / block as f64).collect();
    let loud = |p: f64| -0.691 + 10.0 * p.max(1e-12).log10();
    let mean = |l: &[f64]| (!l.is_empty()).then(|| l.iter().sum::<f64>() / l.len() as f64);
    let abs: Vec<f64> = powers.iter().copied().filter(|&p| loud(p) > -70.0).collect();
    let rel = loud(mean(&abs)?) - 10.0;
    let gated: Vec<f64> = abs.into_iter().filter(|&p| loud(p) > rel).collect();
    mean(&gated).map(loud)
}

/// Đỉnh (dBFS)
pub fn peak_db(x: &[f32]) -> f64 {
    20.0 * (x.iter().fold(0f32, |m, v| m.max(v.abs())) as f64).max(1e-9).log10()
}

/// Cân âm lượng về `target` LUFS rồi chặn đỉnh ở `PEAK_DB` (chặn có nhìn trước 5 ms, nhả 80 ms: không méo tiếng)
pub fn normalize(x: &[f32], rate: u32, target: f64) -> Vec<f32> {
    let Some(l) = lufs(x, rate) else { return x.to_vec() };
    let gain = 10f64.powf(((target - l).clamp(-30.0, 30.0)) / 20.0) as f32;
    let y: Vec<f32> = x.iter().map(|v| v * gain).collect();
    limit(&y, rate, PEAK_DB)
}

/// Chặn đỉnh: hệ số giảm tính trên cửa sổ nhìn trước, nhả từ từ
pub fn limit(x: &[f32], rate: u32, ceiling_db: f64) -> Vec<f32> {
    let ceil = 10f64.powf(ceiling_db / 20.0) as f32;
    let look = (rate as usize * 5 / 1000).max(1);
    let release = (-1.0 / (rate as f64 * 0.08)).exp() as f32;
    // Hệ số cần ở từng mẫu, rồi lấy nhỏ nhất trong cửa sổ nhìn trước
    let need: Vec<f32> = x.iter().map(|v| if v.abs() > ceil { ceil / v.abs() } else { 1.0 }).collect();
    let mut out = Vec::with_capacity(x.len());
    let mut g = 1f32;
    let mut win: std::collections::VecDeque<(usize, f32)> = std::collections::VecDeque::new();
    for i in 0..x.len() + look {
        if i < x.len() {
            while win.back().is_some_and(|&(_, v)| v >= need[i]) {
                win.pop_back();
            }
            win.push_back((i, need[i]));
        }
        if i < look {
            continue;
        }
        let at = i - look;
        while win.front().is_some_and(|&(j, _)| j + look < at) {
            win.pop_front();
        }
        let want = win.front().map_or(1.0, |&(_, v)| v);
        g = if want < g { want } else { want - (want - g) * release };
        out.push((x[at] * g).clamp(-ceil, ceil));
    }
    out
}

/// RMS theo từng khung 10 ms
pub(crate) fn frame_rms(x: &[f32], rate: u32) -> (usize, Vec<f32>) {
    let n = (rate as usize / 100).max(1);
    (n, x.chunks(n).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect())
}

pub(crate) fn percentile(v: &[f32], p: f64) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    s[((s.len() - 1) as f64 * p) as usize]
}

/// Cắt khoảng lặng đầu và cuối, chừa 120 ms trước và 200 ms sau tiếng nói, vuốt 10 ms ở hai đầu.
/// Không thấy tiếng nói thì giữ nguyên.
pub fn trim(x: &[f32], rate: u32) -> Vec<f32> {
    let (n, rms) = frame_rms(x, rate);
    let peak = rms.iter().fold(0f32, |m, v| m.max(*v));
    if peak < 1e-4 {
        return x.to_vec();
    }
    // Ngưỡng: cao hơn nền ồn rõ rệt nhưng không quá 40 dB dưới chỗ to nhất
    let thr = (peak * 0.01).max(percentile(&rms, 0.1) * 2.5).min(peak * 0.3);
    let (Some(a), Some(b)) = (rms.iter().position(|&v| v > thr), rms.iter().rposition(|&v| v > thr)) else { return x.to_vec() };
    let start = (a * n).saturating_sub(rate as usize * 120 / 1000);
    let end = ((b + 1) * n + rate as usize * 200 / 1000).min(x.len());
    let mut y = x[start..end].to_vec();
    fade(&mut y, rate as usize / 100);
    y
}

fn fade(y: &mut [f32], f: usize) {
    let f = f.min(y.len() / 2);
    let len = y.len();
    for i in 0..f {
        let g = i as f32 / f as f32;
        y[i] *= g;
        y[len - 1 - i] *= g;
    }
}

fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos()).collect()
}

/// Lọc ồn phòng bằng trừ phổ: học phổ ồn từ các khung yên nhất của chính bản thu, rồi giảm từng dải tần theo
/// tỉ lệ tiếng/ồn (giảm tối đa khoảng 16 dB để tiếng không bị "ống"). Bản thu không có chỗ nào yên rõ
/// (tiếng ồn ngang tiếng nói, hoặc không có khoảng nghỉ) thì giữ nguyên.
pub fn denoise(x: &[f32], rate: u32) -> Vec<f32> {
    let n = ((rate as f64 * 0.032) as usize).next_power_of_two().clamp(256, 4096);
    let hop = n / 4;
    if x.len() < n * 4 {
        return x.to_vec();
    }
    let w = hann(n);
    let mut planner = FftPlanner::<f32>::new();
    let (fft, ifft) = (planner.plan_fft_forward(n), planner.plan_fft_inverse(n));
    // Đệm đầu cuối để mẫu đầu và cuối cũng được phủ đủ cửa sổ
    let mut pad = vec![0f32; n];
    pad.extend_from_slice(x);
    pad.extend(std::iter::repeat_n(0f32, n));
    let frames = (pad.len() - n) / hop + 1;
    let spec: Vec<Vec<Complex<f32>>> = (0..frames)
        .map(|f| {
            let mut buf: Vec<Complex<f32>> = (0..n).map(|i| Complex::new(pad[f * hop + i] * w[i], 0.0)).collect();
            fft.process(&mut buf);
            buf
        })
        .collect();
    let bins = n / 2 + 1;
    let energy: Vec<f32> = spec.iter().map(|s| s[..bins].iter().map(|c| c.norm_sqr()).sum::<f32>()).collect();
    // Chỉ lấy khung thật của bản thu (bỏ khung toàn đệm 0)
    let real: Vec<f32> = energy.iter().copied().filter(|&e| e > 1e-12).collect();
    let (quiet, loud) = (percentile(&real, 0.12), percentile(&real, 0.9));
    if real.len() < 20 || quiet <= 0.0 || loud / quiet < 10.0 {
        return x.to_vec();
    }
    let noise_frames: Vec<&Vec<Complex<f32>>> = spec.iter().zip(&energy).filter(|(_, &e)| e > 1e-12 && e <= quiet).map(|(s, _)| s).collect();
    let noise: Vec<f32> = (0..bins).map(|k| noise_frames.iter().map(|s| s[k].norm_sqr()).sum::<f32>() / noise_frames.len() as f32).collect();
    let (over, floor) = (2.0f32, 0.16f32);
    let mut prev = vec![1f32; bins];
    let mut out = vec![0f32; pad.len()];
    let mut norm = vec![0f32; pad.len()];
    for (f, s) in spec.into_iter().enumerate() {
        let raw: Vec<f32> = (0..bins).map(|k| (1.0 - over * noise[k] / s[k].norm_sqr().max(1e-12)).max(floor * floor).sqrt()).collect();
        // Làm mượt theo tần số (3 dải) và theo thời gian (nhả chậm) để bớt tiếng "lấp lánh"
        let mut g: Vec<f32> = (0..bins).map(|k| (raw[k.saturating_sub(1)] + raw[k] + raw[(k + 1).min(bins - 1)]) / 3.0).collect();
        for k in 0..bins {
            g[k] = g[k].max(prev[k] * 0.55);
        }
        prev.clone_from(&g);
        let mut buf = s;
        for k in 0..bins {
            buf[k] *= g[k];
            if k > 0 && k < n - k {
                buf[n - k] = buf[k].conj();
            }
        }
        ifft.process(&mut buf);
        for i in 0..n {
            out[f * hop + i] += buf[i].re / n as f32 * w[i];
            norm[f * hop + i] += w[i] * w[i];
        }
    }
    out[n..n + x.len()].iter().zip(&norm[n..n + x.len()]).map(|(v, d)| if *d > 1e-6 { v / d } else { 0.0 }).collect()
}

/// Co giãn độ dài theo `ratio` (độ dài mới / độ dài cũ) mà giữ cao độ: WSOLA, khung 30 ms, chồng một nửa,
/// tìm vị trí khớp sóng nhất trong ±7,5 ms để không bị rè.
pub fn stretch(x: &[f32], rate: u32, ratio: f64) -> Vec<f32> {
    if (ratio - 1.0).abs() < 0.005 || x.is_empty() {
        return x.to_vec();
    }
    let n = ((rate as f64 * 0.03) as usize).max(64) & !1;
    let hs = n / 2;
    let tol = n / 4;
    let target = (x.len() as f64 * ratio).round() as usize;
    if x.len() < n * 2 {
        return x.to_vec();
    }
    let w = hann(n);
    let mut out = vec![0f32; target + n];
    let mut norm = vec![0f32; target + n];
    let max_start = x.len() - n;
    let mut prev: usize = 0;
    let mut k = 0usize;
    loop {
        let at = k * hs;
        if at >= target {
            break;
        }
        let nominal = ((at as f64 / ratio) as usize).min(max_start);
        let best = if k == 0 {
            0
        } else {
            // Đoạn tự nhiên nối tiếp khung trước, so với các vị trí quanh vị trí danh nghĩa
            let nat = (prev + hs).min(max_start);
            let (lo, hi) = (nominal.saturating_sub(tol), (nominal + tol).min(max_start));
            let mut best = (nominal, f32::MIN);
            for c in (lo..=hi).step_by(2) {
                let mut s = 0f32;
                for i in (0..hs).step_by(4) {
                    s += x[nat + i] * x[c + i];
                }
                if s > best.1 {
                    best = (c, s);
                }
            }
            best.0
        };
        for i in 0..n {
            out[at + i] += x[best + i] * w[i];
            norm[at + i] += w[i];
        }
        prev = best;
        k += 1;
    }
    out.truncate(target);
    out.iter().zip(&norm).map(|(v, d)| if *d > 0.05 { v / d } else { *v }).collect()
}

/// Dịch cao độ `semis` bán cung mà giữ độ dài: co giãn rồi đổi tần số mẫu về như cũ
pub fn pitch_shift(x: &[f32], rate: u32, semis: f32) -> Vec<f32> {
    if semis.abs() < 0.05 || x.is_empty() {
        return x.to_vec();
    }
    let r = 2f64.powf(semis as f64 / 12.0);
    let y = stretch(x, rate, r);
    let mut out: Vec<f32> = (0..x.len())
        .map(|i| {
            let pos = i as f64 * r;
            let (a, f) = (pos as usize, pos.fract() as f32);
            let (p, q) = (y.get(a).copied().unwrap_or(0.0), y.get(a + 1).copied().unwrap_or(0.0));
            p + (q - p) * f
        })
        .collect();
    out.truncate(x.len());
    out
}

/// Tỉ lệ co giãn để dài `want_ms`, trong giới hạn ±`FIT_MAX`
pub fn fit_ratio(len: usize, rate: u32, want_ms: u32) -> f64 {
    if want_ms == 0 || len == 0 || rate == 0 {
        return 1.0;
    }
    let ms = len as f64 * 1000.0 / rate as f64;
    (want_ms as f64 / ms).clamp(1.0 - FIT_MAX, 1.0 + FIT_MAX)
}

/// Các bước xử lý bản thu
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fx {
    pub denoise: bool,
    pub trim: bool,
    pub loud: bool,
    /// Độ dài tiếng gốc cần khớp (mili giây), 0 = không khớp
    pub fit_ms: u32,
}

/// Bước trước khi đổi giọng: lọc ù, lọc ồn, cắt lặng
pub fn clean(x: &[f32], rate: u32, fx: &Fx) -> Vec<f32> {
    let mut y = highpass(x, rate, 80.0);
    if fx.denoise {
        y = denoise(&y, rate);
    }
    if fx.trim {
        y = trim(&y, rate);
    }
    y
}

/// Bước cuối: khớp độ dài, cân âm lượng
pub fn finish(x: &[f32], rate: u32, fx: &Fx) -> Vec<f32> {
    let mut y = if fx.fit_ms > 0 { stretch(x, rate, fit_ratio(x.len(), rate, fx.fit_ms)) } else { x.to_vec() };
    if fx.loud {
        y = normalize(&y, rate, TARGET_LUFS);
    } else {
        y = limit(&y, rate, -0.3);
    }
    y
}

/// Các tần số mẫu MP3 ghi được
const MP3_RATES: [u32; 6] = [16000, 22050, 24000, 32000, 44100, 48000];

/// Mã hoá MP3 một kênh, 96 kbps (tần số lạ thì đổi về 44,1 kHz trước)
pub fn encode_mp3(x: &[f32], rate: u32) -> Result<Vec<u8>, String> {
    let (pcm, rate) = if MP3_RATES.contains(&rate) { (x.to_vec(), rate) } else { (from_i16(&super::unreal_voice::resample(&to_i16(x), rate, 44100)), 44100) };
    let mut enc = rusty_mp3::Mp3Encoder::new(rusty_mp3::Mp3EncoderConfig { bitrate_kbps: if rate >= 32000 { 96 } else { 64 }, vbr_quality: None });
    enc.push_pcm_f32(&pcm, 1, rate).map_err(|e| format!("Không mã hoá được MP3: {e:?}"))?;
    enc.finish();
    let mut out = Vec::new();
    while let Ok(p) = enc.next_packet() {
        out.extend(p);
    }
    if out.is_empty() {
        return Err("Không mã hoá được MP3".into());
    }
    Ok(out)
}

/// WAV PCM 16 bit một kênh
pub fn wav(x: &[f32], rate: u32) -> Vec<u8> {
    let pcm = to_i16(x);
    let mut b = Vec::with_capacity(44 + pcm.len() * 2);
    let data = (pcm.len() * 2) as u32;
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    for s in pcm {
        b.extend(s.to_le_bytes());
    }
    b
}

/// Đỉnh sóng để vẽ: `cols` cột, mỗi cột 0..255
pub fn peaks(x: &[f32], cols: usize) -> Vec<u8> {
    if x.is_empty() || cols == 0 {
        return vec![];
    }
    let step = x.len().div_ceil(cols).max(1);
    x.chunks(step).map(|c| (c.iter().fold(0f32, |m, v| m.max(v.abs())).min(1.0) * 255.0).round() as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: u32 = 48000;

    /// Tiếng giả: tiếng "nói" (nhiều hoạ âm, lên xuống) ở giữa, hai đầu là ồn nhẹ
    fn sample(noise: f32) -> Vec<f32> {
        let mut seed = 12345u32;
        let mut rnd = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        };
        (0..R as usize * 3)
            .map(|i| {
                let t = i as f32 / R as f32;
                let speech = if (0.8..2.2).contains(&t) {
                    let env = (std::f32::consts::PI * (t - 0.8) / 1.4).sin() * (0.6 + 0.4 * (t * 9.0).sin());
                    (1..6).map(|h| (2.0 * std::f32::consts::PI * 140.0 * h as f32 * t).sin() / h as f32).sum::<f32>() * 0.3 * env
                } else {
                    0.0
                };
                speech + noise * rnd()
            })
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn loudness_reaches_target_and_peak_is_capped() {
        let x = sample(0.002);
        let y = normalize(&x, R, TARGET_LUFS);
        let l = lufs(&y, R).unwrap();
        assert!((l - TARGET_LUFS).abs() < 1.0, "lufs {l}");
        assert!(peak_db(&y) <= PEAK_DB + 0.05, "peak {}", peak_db(&y));
        assert_eq!(y.len(), x.len());
    }

    #[test]
    fn lufs_of_full_scale_sine_is_about_minus_three() {
        // Sóng sin 1 kHz biên độ 1 đo khoảng -3 LUFS theo chuẩn
        let x: Vec<f32> = (0..R as usize * 2).map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / R as f32).sin()).collect();
        let l = lufs(&x, R).unwrap();
        assert!((l + 3.01).abs() < 0.2, "lufs {l}");
    }

    #[test]
    fn trim_cuts_silence_but_keeps_speech() {
        let x = sample(0.001);
        let y = trim(&x, R);
        let ms = y.len() as f32 * 1000.0 / R as f32;
        // Tiếng nói 1,4 giây + 0,32 giây chừa, ngưỡng có thể ăn vào phần đầu cuối rất nhỏ của tiếng
        assert!((1300.0..1800.0).contains(&ms), "{ms} ms");
    }

    #[test]
    fn denoise_lowers_noise_and_keeps_speech() {
        let x = sample(0.02);
        let y = denoise(&x, R);
        assert_eq!(y.len(), x.len());
        let quiet = |v: &[f32]| rms(&v[..(R as usize / 2)]);
        let talk = |v: &[f32]| rms(&v[(R as usize * 14 / 10)..(R as usize * 16 / 10)]);
        assert!(quiet(&y) < quiet(&x) * 0.35, "noise {} -> {}", quiet(&x), quiet(&y));
        assert!(talk(&y) > talk(&x) * 0.8, "speech {} -> {}", talk(&x), talk(&y));
    }

    #[test]
    fn denoise_leaves_clean_take_alone() {
        // Không có chỗ yên rõ ràng: không đụng tới
        let x: Vec<f32> = (0..R as usize).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        assert_eq!(denoise(&x, R), x);
    }

    #[test]
    fn stretch_changes_length_and_keeps_pitch() {
        let x: Vec<f32> = (0..R as usize).map(|i| (2.0 * std::f32::consts::PI * 220.0 * i as f32 / R as f32).sin() * 0.5).collect();
        for ratio in [0.85, 1.15] {
            let y = stretch(&x, R, ratio);
            assert_eq!(y.len(), (x.len() as f64 * ratio).round() as usize);
            // Đếm lần đổi dấu ở đoạn giữa: cao độ giữ nguyên thì số lần trên mỗi giây không đổi
            let mid = &y[y.len() / 4..y.len() * 3 / 4];
            let zc = mid.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 / (mid.len() as f32 / R as f32);
            assert!((zc - 220.0).abs() < 8.0, "ratio {ratio}: {zc} Hz");
        }
        assert_eq!(fit_ratio(R as usize, R, 2000), 1.15);
        // Dịch lên 12 bán cung: gấp đôi tần số, giữ độ dài
        let y = pitch_shift(&x, R, 12.0);
        assert_eq!(y.len(), x.len());
        let mid = &y[y.len() / 4..y.len() * 3 / 4];
        let zc = mid.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 / (mid.len() as f32 / R as f32);
        assert!((zc - 440.0).abs() < 15.0, "{zc} Hz");
        assert_eq!(fit_ratio(R as usize, R, 900), 0.9);
    }

    #[test]
    fn mp3_round_trip_keeps_length() {
        let x = sample(0.0);
        let mp3 = encode_mp3(&x, R).unwrap();
        let (pcm, rate) = super::super::wave::decode_mono(&mp3).unwrap();
        assert_eq!(rate, R);
        assert!((pcm.len() as i64 - x.len() as i64).abs() < 1200, "{} vs {}", pcm.len(), x.len());
        // Tần số lạ được đổi về 44,1 kHz
        let mp3 = encode_mp3(&x[..R as usize], 11025).unwrap();
        assert_eq!(super::super::wave::decode_mono(&mp3).unwrap().1, 44100);
    }

    #[test]
    fn wav_is_readable() {
        let x = sample(0.0);
        let (pcm, rate) = super::super::wave::decode_any(&wav(&x, R)).unwrap();
        assert_eq!((pcm.len(), rate), (x.len(), R));
    }
}
