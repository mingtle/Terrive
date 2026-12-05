//! 글자 그리기: 글꼴에서 글자 모양을 필요할 때마다 뽑아 한 장의 텍스처(아틀라스)에 모아 두고,
//! 화면 위에 사각형으로 붙인다. 이름표, 말풍선, 화면 정보에 쓴다.
//! ab_glyph는 이 파일 밖으로 노출하지 않는다.

use std::collections::HashMap;
use std::sync::OnceLock;

use ab_glyph::{Font, FontRef, ScaleFont, VariableFont};

pub(crate) const ATLAS_SIZE: u32 = 2048;
/// 가변 글꼴 굵기 (100 가늘게 ~ 900 굵게). 작은 화면 글씨가 잘 읽히도록 조금 굵게.
const WEIGHT: f32 = 600.0;
/// 글자 사이 여백 (번짐 방지)
const PAD: u32 = 2;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Glyph {
    /// 아틀라스 안 위치 (0~1)
    pub uv: [f32; 4],
    /// 그림 크기 (px)
    pub width: f32,
    pub height: f32,
    /// 기준선 위 펜 위치에서 그림 왼쪽 위까지 (px)
    pub left: f32,
    pub top: f32,
    pub advance: f32,
}

pub(crate) struct GlyphCache {
    font: FontRef<'static>,
    pub pixels: Vec<u8>,
    pub dirty: bool,
    /// 바뀐 줄 범위 [처음, 끝) (이 줄들만 다시 올린다)
    pub dirty_rows: (u32, u32),
    /// (글자, 크기 px)마다 따로 그려 둔다: 줄여 쓰면 흐려지므로 쓰는 크기 그대로 그린다
    glyphs: HashMap<(char, u16), Option<Glyph>>,
    cursor_x: u32,
    cursor_y: u32,
    row_height: u32,
}

impl GlyphCache {
    pub fn new(font_data: &'static [u8]) -> Result<Self, String> {
        let mut font = FontRef::try_from_slice(font_data).map_err(|e| e.to_string())?;
        // 가변 글꼴이 아니면 아무 일도 하지 않는다
        font.set_variation(b"wght", WEIGHT);
        let _ = MEASURE.set(font.clone());
        let mut pixels = vec![0; (ATLAS_SIZE * ATLAS_SIZE) as usize];
        crate::icons::bake(&mut pixels);
        Ok(Self {
            font,
            pixels,
            dirty: true,
            dirty_rows: (0, ATLAS_SIZE),
            glyphs: HashMap::new(),
            cursor_x: PAD,
            cursor_y: PAD,
            row_height: 0,
        })
    }

    /// (기준선까지 높이, 줄 높이) px
    pub fn metrics(&self, px: u16) -> (f32, f32) {
        let scaled = self.font.as_scaled(px as f32);
        (
            scaled.ascent(),
            scaled.ascent() - scaled.descent() + scaled.line_gap(),
        )
    }

    /// 글자 정보. 처음 보는 글자면 아틀라스에 그려 넣는다. 그릴 모양이 없으면(공백 등) uv 없는 글자.
    pub fn glyph(&mut self, c: char, px: u16) -> Glyph {
        if let Some(g) = self.glyphs.get(&(c, px)) {
            return g.unwrap_or_else(|| self.blank(c, px));
        }
        let g = self.rasterize(c, px);
        self.glyphs.insert((c, px), g);
        g.unwrap_or_else(|| self.blank(c, px))
    }

    fn blank(&self, c: char, px: u16) -> Glyph {
        let id = self.font.glyph_id(c);
        Glyph {
            uv: [0.0; 4],
            width: 0.0,
            height: 0.0,
            left: 0.0,
            top: 0.0,
            advance: self.font.as_scaled(px as f32).h_advance(id),
        }
    }

    fn rasterize(&mut self, c: char, px: u16) -> Option<Glyph> {
        let scaled = self.font.as_scaled(px as f32);
        let id = self.font.glyph_id(c);
        let advance = scaled.h_advance(id);
        let glyph = id.with_scale_and_position(px as f32, ab_glyph::point(0.0, 0.0));
        let outlined = self.font.outline_glyph(glyph)?;
        let bounds = outlined.px_bounds();
        let (w, h) = (bounds.width().ceil() as u32, bounds.height().ceil() as u32);
        if w == 0 || h == 0 {
            return None;
        }
        // 선반(shelf) 방식으로 자리 찾기. 가득 차면 처음부터 다시 쓴다.
        if self.cursor_x + w + PAD > ATLAS_SIZE {
            self.cursor_x = PAD;
            self.cursor_y += self.row_height + PAD;
            self.row_height = 0;
        }
        // 아래쪽은 그림표 칸
        let limit = ATLAS_SIZE - crate::icons::ROWS * crate::icons::CELL;
        if self.cursor_y + h + PAD > limit {
            self.pixels[..(limit * ATLAS_SIZE) as usize].fill(0);
            self.dirty_rows = (0, limit);
            self.glyphs.clear();
            self.cursor_x = PAD;
            self.cursor_y = PAD;
            self.row_height = 0;
        }
        let (x0, y0) = (self.cursor_x, self.cursor_y);
        outlined.draw(|x, y, coverage| {
            let (px, py) = (x0 + x, y0 + y);
            if px < ATLAS_SIZE && py < ATLAS_SIZE {
                self.pixels[(py * ATLAS_SIZE + px) as usize] = (coverage * 255.0).round() as u8;
            }
        });
        self.cursor_x += w + PAD;
        self.row_height = self.row_height.max(h);
        if !self.dirty {
            self.dirty_rows = (y0, y0 + h);
        } else {
            self.dirty_rows = (self.dirty_rows.0.min(y0), self.dirty_rows.1.max(y0 + h));
        }
        self.dirty = true;
        let s = ATLAS_SIZE as f32;
        Some(Glyph {
            uv: [
                x0 as f32 / s,
                y0 as f32 / s,
                (x0 + w) as f32 / s,
                (y0 + h) as f32 / s,
            ],
            width: w as f32,
            height: h as f32,
            left: bounds.min.x,
            top: bounds.min.y,
            advance,
        })
    }
}

/// 글자 하나를 놓을 자리 (글 상자 왼쪽 위 기준, 화면 px)
pub(crate) struct Placed {
    pub glyph: Glyph,
    pub x: f32,
    pub y: f32,
}

pub(crate) struct Layout {
    pub glyphs: Vec<Placed>,
    pub width: f32,
    pub height: f32,
}

/// 글자 크기만 재는 글꼴 (그리지 않고 어디서나 잰다). 처음 글꼴을 정할 때 함께 정한다
static MEASURE: OnceLock<FontRef<'static>> = OnceLock::new();

/// 글을 그렸을 때의 (폭, 높이) px. `layout`과 같은 규칙으로 잰다. 글꼴이 아직 없으면 None
pub fn measure(text: &str, size: f32, max_width: Option<f32>) -> Option<(f32, f32)> {
    let font = MEASURE.get()?;
    let px = size.round().clamp(4.0, 200.0);
    let scaled = font.as_scaled(px);
    let line_h = scaled.ascent() - scaled.descent() + scaled.line_gap();
    let (mut x, mut line, mut width) = (0.0f32, 0usize, 0.0f32);
    for c in text.chars() {
        if c == '\n' {
            line += 1;
            x = 0.0;
            continue;
        }
        let advance = scaled.h_advance(font.glyph_id(c));
        if let Some(max) = max_width
            && x > 0.0
            && x + advance > max
        {
            line += 1;
            x = 0.0;
            if c == ' ' {
                continue;
            }
        }
        x += advance;
        width = width.max(x);
    }
    Some((width, (line + 1) as f32 * line_h))
}

/// 줄바꿈(\n, 최대 폭)을 처리해 글자 자리를 정한다
pub(crate) fn layout(
    cache: &mut GlyphCache,
    text: &str,
    size: f32,
    max_width: Option<f32>,
) -> Layout {
    let px = size.round().clamp(4.0, 200.0) as u16;
    let (ascent, line_h) = cache.metrics(px);
    let mut glyphs = Vec::new();
    let (mut x, mut line) = (0.0f32, 0usize);
    let mut width = 0.0f32;
    for c in text.chars() {
        if c == '\n' {
            line += 1;
            x = 0.0;
            continue;
        }
        let g = cache.glyph(c, px);
        let advance = g.advance;
        if let Some(max) = max_width
            && x > 0.0
            && x + advance > max
        {
            line += 1;
            x = 0.0;
            if c == ' ' {
                continue;
            }
        }
        glyphs.push(Placed {
            glyph: g,
            x: x + g.left,
            y: line as f32 * line_h + ascent + g.top,
        });
        x += advance;
        width = width.max(x);
    }
    Layout {
        glyphs,
        width,
        height: (line + 1) as f32 * line_h,
    }
}

#[cfg(test)]
mod measure_tests {
    use super::*;

    #[test]
    fn measuring_matches_layout() {
        let data: &'static [u8] = include_bytes!("../../../assets/fonts/NotoSansKR-VF.ttf");
        let mut cache = GlyphCache::new(data).unwrap();
        for (text, size, max) in [
            ("가방 · 11 / 24칸", 13.0, None),
            ("Terrive", 64.0, None),
            (
                "물건을 끌어 바닥에 놓으면 누구나 주울 수 있어요",
                12.0,
                Some(150.0),
            ),
        ] {
            let lay = layout(&mut cache, text, size, max);
            let (w, h) = measure(text, size, max).unwrap();
            assert!((w - lay.width).abs() < 0.01, "{text}: {w} {}", lay.width);
            assert!((h - lay.height).abs() < 0.01);
        }
    }
}
