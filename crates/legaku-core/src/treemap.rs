//! Peta kotak: tiap barang jadi satu kotak yang luasnya sebanding dengan ukurannya.
//! Memakai cara "squarified" supaya kotaknya mendekati persegi dan mudah dibaca.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// `sizes` harus urut dari yang terbesar. Hasilnya sejajar dengan `sizes`.
pub fn layout(sizes: &[u64], area: Rect) -> Vec<Rect> {
    let total: f64 = sizes.iter().map(|&s| s as f64).sum();
    if total <= 0.0 || area.w <= 0.0 || area.h <= 0.0 {
        return vec![Rect { w: 0.0, h: 0.0, ..area }; sizes.len()];
    }
    let scale = area.w as f64 * area.h as f64 / total;
    let areas: Vec<f64> = sizes.iter().map(|&s| s as f64 * scale).collect();
    let mut out = Vec::with_capacity(sizes.len());
    let mut left = area;
    let mut at = 0;
    while at < areas.len() {
        let side = left.w.min(left.h) as f64;
        let mut end = at + 1;
        let mut sum = areas[at];
        let mut worst = ratio(&areas[at..end], sum, side);
        while end < areas.len() {
            let next = ratio(&areas[at..=end], sum + areas[end], side);
            if next > worst {
                break;
            }
            sum += areas[end];
            worst = next;
            end += 1;
        }
        left = place(&areas[at..end], sum, left, &mut out);
        at = end;
    }
    out
}

/// Perbandingan sisi terburuk dalam satu baris.
fn ratio(row: &[f64], sum: f64, side: f64) -> f64 {
    let (max, min) = (row[0], row[row.len() - 1]);
    let (s2, side2) = (sum * sum, side * side);
    if min <= 0.0 || s2 <= 0.0 { f64::INFINITY } else { (side2 * max / s2).max(s2 / (side2 * min)) }
}

fn place(row: &[f64], sum: f64, area: Rect, out: &mut Vec<Rect>) -> Rect {
    let wide = area.w >= area.h;
    let side = if wide { area.h } else { area.w };
    let thick = if side > 0.0 { ((sum / side as f64) as f32).min(if wide { area.w } else { area.h }) } else { 0.0 };
    let mut offset = 0.0;
    for &a in row {
        let long = if sum > 0.0 { (a / sum) as f32 * side } else { 0.0 };
        out.push(if wide {
            Rect { x: area.x, y: area.y + offset, w: thick, h: long }
        } else {
            Rect { x: area.x + offset, y: area.y, w: long, h: thick }
        });
        offset += long;
    }
    if wide {
        Rect { x: area.x + thick, w: (area.w - thick).max(0.0), ..area }
    } else {
        Rect { y: area.y + thick, h: (area.h - thick).max(0.0), ..area }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect { x: 0.0, y: 0.0, w: 600.0, h: 400.0 };

    #[test]
    fn luas_sebanding_dan_tidak_keluar() {
        let sizes = [600, 600, 400, 300, 200, 200, 100, 3, 1, 0];
        let boxes = layout(&sizes, AREA);
        let total: u64 = sizes.iter().sum();
        assert_eq!(boxes.len(), sizes.len());
        for (s, r) in sizes.iter().zip(&boxes) {
            let want = *s as f32 / total as f32 * 240_000.0;
            assert!((r.w * r.h - want).abs() < 5.0, "{s}: {r:?}");
            assert!(r.x >= -0.01 && r.y >= -0.01 && r.x + r.w <= 600.1 && r.y + r.h <= 400.1, "{r:?}");
        }
    }

    #[test]
    fn tidak_tumpang_tindih() {
        let boxes = layout(&[50, 40, 30, 20, 10, 5, 5], AREA);
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
                let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                assert!(w < 0.05 || h < 0.05, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn kosong() {
        assert!(layout(&[], AREA).is_empty());
        assert_eq!(layout(&[0, 0], AREA).len(), 2);
    }
}
