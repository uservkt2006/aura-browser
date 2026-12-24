//! Wallpaper bawaan: dilukis per piksel dengan rumus, jadi tidak ada berkas gambar.
//! Semua fungsi menerima koordinat ternormalisasi: x dari 0 sampai rasio layar, y dari 0 (atas) sampai 1.

type Rgb = [f32; 3];

pub const NAMES: [&str; 6] = ["Sâm panh", "Sương ngọc", "Đất nung", "Biển lặng", "Mận chín", "Bình minh"];

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

fn noise(x: f32, y: f32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (i, j) = (xi as i32, yi as i32);
    let a = hash(i, j) + (hash(i + 1, j) - hash(i, j)) * ux;
    let b = hash(i, j + 1) + (hash(i + 1, j + 1) - hash(i, j + 1)) * ux;
    a + (b - a) * uy
}

fn fbm(mut x: f32, mut y: f32, octaves: u32) -> f32 {
    let (mut sum, mut amp) = (0.0, 0.5);
    for _ in 0..octaves {
        sum += noise(x, y) * amp;
        (x, y) = (x * 1.6 - y * 1.2 + 7.3, x * 1.2 + y * 1.6 + 3.1);
        amp *= 0.5;
    }
    sum
}

fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hex(c: u32) -> Rgb {
    [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn add(a: Rgb, b: Rgb, k: f32) -> Rgb {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

/// Gradasi beberapa warna yang berjarak sama.
fn ramp(stops: &[u32], t: f32) -> Rgb {
    let p = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let i = (p as usize).min(stops.len() - 2);
    mix(hex(stops[i]), hex(stops[i + 1]), p - i as f32)
}

fn stars(x: f32, y: f32, density: f32) -> f32 {
    let (gx, gy) = (x * 90.0, y * 90.0);
    let (i, j) = (gx.floor() as i32, gy.floor() as i32);
    if hash(i, j) > density {
        return 0.0;
    }
    let (cx, cy) = (0.2 + 0.6 * hash(i + 91, j), 0.2 + 0.6 * hash(i, j + 57));
    let d = ((gx - i as f32 - cx).powi(2) + (gy - j as f32 - cy).powi(2)).sqrt();
    smooth(0.13, 0.0, d) * (0.35 + 0.65 * hash(i + 13, j + 29))
}

/// Cao độ đường chân trời tại x; `rough` càng lớn càng gồ ghề.
fn ridge(x: f32, seed: f32, base: f32, amp: f32, scale: f32) -> f32 {
    base - amp * fbm(x * scale + seed, seed * 1.7, 5)
}

/// Buổi trong ngày cho nền Aura: 0 sáng, 1 trưa, 2 chiều, 3 tối.
pub fn phase(hour: u16) -> usize {
    match hour {
        5..=9 => 0,
        10..=15 => 1,
        16..=18 => 2,
        _ => 3,
    }
}


/// Một dải hào quang mềm: sóng sin bị nhiễu fbm bẻ cong, sáng ở mép dưới rồi tan dần lên.
fn band(x: f32, y: f32, seed: f32, base: f32, slope: f32) -> f32 {
    let edge = base + slope * x + (fbm(x * 1.35 + seed, seed * 1.7, 4) - 0.47) * 0.42;
    let h = edge - y; // dương khi ở trên mép dải
    let rays = 0.55 + 0.45 * noise(x * 22.0 + h * 3.0 + seed, seed);
    smooth(-0.02, 0.03, h) * (-h.max(0.0) * 5.2).exp() * rays
}

/// Quả cầu sáng mềm (hào quang) tại (cx, cy).
fn orb(x: f32, y: f32, cx: f32, cy: f32, reach: f32) -> f32 {
    let d = (x - cx).hypot((y - cy) * 1.25);
    (-d * reach).exp()
}

/// Nền gradient Aura dùng chung: trời nhiều lớp, ba dải cực quang, hào quang,
/// sao mờ và chân trời tối ở đáy để chữ trắng luôn đọc được.
fn gradient(x: f32, y: f32, ar: f32, sky: &[u32], bands: [(u32, u32); 3], glow: u32, seed: f32, bright: f32) -> Rgb {
    let mut c = ramp(sky, (y * 1.12).powf(1.25));
    c = add(c, [0.92, 0.94, 1.0], stars(x, y, 0.20) * smooth(0.62, 0.08, y) * 0.75);
    for (i, (a, b)) in bands.iter().enumerate() {
        let k = i as f32;
        let v = band(x, y, seed + k * 7.0, 0.34 + k * 0.13, -0.10 + k * 0.07);
        c = add(c, mix(hex(*a), hex(*b), smooth(0.05, 0.75, y)), v * (0.34 + 0.16 * bright));
    }
    c = add(c, hex(glow), orb(x, y, ar * 0.78, 0.30, 3.4) * 0.34 * bright);
    c = add(c, hex(bands[0].0), orb(x, y, ar * 0.14, 0.88, 2.6) * 0.30 * bright);
    let horizon = ridge(x, seed + 31.0, 0.97, 0.13, 2.8);
    if y > horizon {
        c = mix(c, hex(sky[0]), smooth(horizon, 1.0, y) * 0.82);
    }
    let v = ((x / ar - 0.5).powi(2) + (y - 0.52).powi(2)) * 0.85;
    mix(c, hex(sky[0]), v.min(0.55))
}

/// Aura Pearl mặc định: than ấm -> nâu sâm panh -> ngọc trai, trầm và ấm.
fn aura(x: f32, y: f32, ar: f32) -> Rgb {
    gradient(x, y, ar, &[0x14110d, 0x241c14, 0x3d2f1f, 0x6b5136, 0x9a7a52],
        [(0xb98a44, 0xd3b578), (0xd3b578, 0xe9d9ae), (0xa85f45, 0xdba583)], 0xe3c88f, 3.0, 0.9)
}

/// Aura sống: buổi trong ngày đổi bảng trời, `heat` (tải bộ nhớ) tăng độ sáng hào quang.
fn aura_live(x: f32, y: f32, ar: f32, heat: f32, phase: usize) -> Rgb {
    const SKY: [[u32; 5]; 4] = [
        [0x1c1712, 0x33281c, 0x5c4630, 0xa3805c, 0xe0c298], // sáng
        [0x161a18, 0x27322c, 0x46584c, 0x7d9687, 0xbcc9a3], // trưa
        [0x1d130e, 0x38231a, 0x66402c, 0xa86a4a, 0xdba583], // chiều
        [0x100f0d, 0x1d1a15, 0x33291d, 0x54432e, 0x7d6547], // tối
    ];
    let bright = 0.55 + heat.clamp(0.0, 1.0) * 0.9;
    gradient(x, y, ar, &SKY[phase.min(3)],
        [(0xb98a44, 0xd3b578), (0xd3b578, 0xe9d9ae), (0xa85f45, 0xdba583)], 0xe3c88f, 3.0, bright)
}

/// Sương ngọc: xanh ngọc trầm trên trời than.
fn cuc_quang(x: f32, y: f32, ar: f32) -> Rgb {
    gradient(x, y, ar, &[0x0d1512, 0x16241e, 0x24382e, 0x3a5a4a, 0x5d8570],
        [(0x5d9687, 0xa8c8b8), (0xa8c8b8, 0xe9d9ae), (0x7f9162, 0xbcc9a3)], 0xa8c8b8, 11.0, 0.9)
}

/// Đất nung: terracotta trầm chuyển mật ong.
fn hoang_hon(x: f32, y: f32, ar: f32) -> Rgb {
    gradient(x, y, ar, &[0x1a120d, 0x332016, 0x573625, 0x8a5638, 0xb9825a],
        [(0xa85f45, 0xdba583), (0xb0707e, 0xe0b7bc), (0xbf8f3d, 0xe8cd8f)], 0xdba583, 19.0, 0.95)
}

/// Biển lặng: đá phiến trầm chuyển sương ngọc, trăng ngọc trai góc phải.
fn dai_duong(x: f32, y: f32, ar: f32) -> Rgb {
    let mut c = gradient(x, y, ar, &[0x10161a, 0x1b262e, 0x2c3f4c, 0x476273, 0x68879a],
        [(0x597d9e, 0x9db8cc), (0x7d92a3, 0xb9c9d4), (0x5d9687, 0xa8c8b8)], 0xb9c9d4, 27.0, 0.85);
    let d = (x - ar * 0.76).hypot(y - 0.26);
    c = add(c, hex(0xf3efe6), smooth(0.085, 0.078, d) * 0.85 + (-d * 6.0).exp() * 0.30);
    c
}

/// Mận chín: mây fbm mận trầm - hồng tro, sao mờ.
fn tinh_van(x: f32, y: f32, ar: f32) -> Rgb {
    let (px, py) = (x * 1.6, y * 1.6);
    let (qx, qy) = (fbm(px, py, 5), fbm(px + 5.2, py + 1.3, 5));
    let (rx, ry) = (fbm(px + 3.6 * qx + 1.7, py + 3.6 * qy + 9.2, 5), fbm(px + 3.6 * qx + 8.3, py + 3.6 * qy + 2.8, 5));
    let f = fbm(px + 3.4 * rx, py + 3.4 * ry, 5);
    let mut c = ramp(&[0x14100f, 0x2a1e22, 0x4a343e, 0x74505e, 0xa87a84, 0xd9b3a6], smooth(0.20, 0.80, f));
    c = mix(c, hex(0x5d9687), smooth(0.48, 0.70, ry) * 0.35 * smooth(0.65, 0.4, f));
    c = mix(c, hex(0x100f0d), smooth(0.50, 0.32, qx) * 0.8);
    c = add(c, [1.0, 0.95, 1.0], stars(x, y, 0.28) * smooth(0.65, 0.35, f));
    let v = ((x / ar - 0.5).powi(2) + (y - 0.5).powi(2)) * 1.0;
    mix(c, hex(0x14110d), v.min(0.65))
}

/// Bình minh: than ấm mở ra hồng tro và sâm panh nhạt, sáng hơn các nền còn lại.
fn binh_minh(x: f32, y: f32, ar: f32) -> Rgb {
    gradient(x, y, ar, &[0x1e1a16, 0x3a3128, 0x66503e, 0xa88468, 0xe0c298],
        [(0x8a84a8, 0xbcb6d4), (0xbe828f, 0xe0b7bc), (0xd3b578, 0xe9d9ae)], 0xe9d9ae, 37.0, 1.0)
}

/// Vẽ nền thành pixel 0x00RRGGBB, chia cho nhiều thread.
/// `heat` = độ sáng hào quang, `phase` = buổi trong ngày; chỉ nền Aura (0) dùng.
pub fn render(scene: usize, heat: f32, phase: usize, w: usize, h: usize) -> Vec<u32> {
    let still = [aura, cuc_quang, hoang_hon, dai_duong, tinh_van, binh_minh][scene.min(NAMES.len() - 1)];
    let f = move |x: f32, y: f32, ar: f32| if scene == 0 { aura_live(x, y, ar, heat, phase) } else { still(x, y, ar) };
    let mut px = vec![0u32; w * h];
    if px.is_empty() {
        return px;
    }
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
    let rows = h.div_ceil(threads);
    let (k, ar) = (1.0 / h as f32, w as f32 / h as f32);
    std::thread::scope(|s| {
        for (n, part) in px.chunks_mut(rows * w).enumerate() {
            s.spawn(move || {
                for (i, p) in part.iter_mut().enumerate() {
                    let (x, y) = (i % w, n * rows + i / w);
                    let c = f(x as f32 * k, y as f32 * k, ar);
                    let d = hash(x as i32, y as i32) - 0.5; // dither: gradasi tidak bergaris
                    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5 + d).clamp(0.0, 255.0) as u32;
                    *p = b(c[0]) << 16 | b(c[1]) << 8 | b(c[2]);
                }
            });
        }
    });
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moi_nen_ve_duoc() {
        for i in 0..NAMES.len() {
            for (w, h) in [(1, 1), (64, 40), (7, 300)] {
                let p = render(i, 0.5, 3, w, h);
                assert_eq!(p.len(), w * h);
            }
            let p = render(i, 0.5, 3, 160, 90);
            assert!(p.iter().any(|c| *c != p[0]), "{} trống", NAMES[i]);
        }
        assert!(render(0, 0.5, 3, 0, 0).is_empty());
        // Aura sống: độ sáng và buổi trong ngày thật sự đổi hình.
        let k = render(0, 0.0, 3, 160, 90);
        assert!(k != render(0, 1.0, 3, 160, 90) && k != render(0, 0.0, phase(12), 160, 90));
    }

    /// Chạy với AURA_PRATINJAU=folder để lưu ảnh xem trước BMP.
    #[test]
    fn pratinjau() {
        let Some(dir) = std::env::var_os("AURA_PRATINJAU") else { return };
        let (w, h) = (960usize, 540usize);
        for (i, name) in NAMES.iter().enumerate() {
            let t = std::time::Instant::now();
            let px = render(i, 0.5, 3, w, h);
            println!("{name}: {:?}", t.elapsed());
            let mut b = b"BM".to_vec();
            b.extend(((54 + w * h * 4) as u32).to_le_bytes());
            b.extend([0; 4]);
            b.extend(54u32.to_le_bytes());
            b.extend(40u32.to_le_bytes());
            b.extend((w as i32).to_le_bytes());
            b.extend((-(h as i32)).to_le_bytes());
            b.extend([1, 0, 32, 0]);
            b.extend([0; 24]);
            px.iter().for_each(|p| b.extend(p.to_le_bytes()));
            std::fs::write(std::path::Path::new(&dir).join(format!("nen{i}.bmp")), b).unwrap();
        }
    }
}
