//! 글자 그리기: 글꼴에서 글자 모양을 필요할 때마다 뽑아 한 장의 텍스처(아틀라스)에 모아 두고,
//! 화면 위에 사각형으로 붙인다. 이름표, 말풍선, 화면 정보에 쓴다.
//! ab_glyph는 이 파일 밖으로 노출하지 않는다.

use std::collections::HashMap;

use ab_glyph::{Font, FontRef, ScaleFont};

/// 아틀라스에 그려 두는 글자 크기 (px). 화면에서는 이것을 줄이거나 늘려 쓴다.
pub(crate) const RASTER_PX: f32 = 40.0;
pub(crate) const ATLAS_SIZE: u32 = 2048;
/// 글자 사이 여백 (번짐 방지)
const PAD: u32 = 2;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Glyph {
    /// 아틀라스 안 위치 (0~1)
    pub uv: [f32; 4],
    /// 그림 크기 (RASTER_PX 기준 px)
    pub width: f32,
    pub height: f32,
    /// 기준선 위 펜 위치에서 그림 왼쪽 위까지 (RASTER_PX 기준 px)
    pub left: f32,
    pub top: f32,
    pub advance: f32,
}

pub(crate) struct GlyphCache {
    font: FontRef<'static>,
    pub pixels: Vec<u8>,
    pub dirty: bool,
    glyphs: HashMap<char, Option<Glyph>>,
    cursor_x: u32,
    cursor_y: u32,
    row_height: u32,
    pub ascent: f32,
    pub line_height: f32,
}

impl GlyphCache {
    pub fn new(font_data: &'static [u8]) -> Result<Self, String> {
        let font = FontRef::try_from_slice(font_data).map_err(|e| e.to_string())?;
        let scaled = font.as_scaled(RASTER_PX);
        let ascent = scaled.ascent();
        let line_height = scaled.ascent() - scaled.descent() + scaled.line_gap();
        Ok(Self {
            font,
            pixels: vec![0; (ATLAS_SIZE * ATLAS_SIZE) as usize],
            dirty: true,
            glyphs: HashMap::new(),
            cursor_x: PAD,
            cursor_y: PAD,
            row_height: 0,
            ascent,
            line_height,
        })
    }

    /// 글자 정보. 처음 보는 글자면 아틀라스에 그려 넣는다. 그릴 모양이 없으면(공백 등) uv 없는 글자.
    pub fn glyph(&mut self, c: char) -> Glyph {
        if let Some(g) = self.glyphs.get(&c) {
            return g.unwrap_or_else(|| self.blank(c));
        }
        let g = self.rasterize(c);
        self.glyphs.insert(c, g);
        g.unwrap_or_else(|| self.blank(c))
    }

    fn blank(&self, c: char) -> Glyph {
        let id = self.font.glyph_id(c);
        Glyph {
            uv: [0.0; 4],
            width: 0.0,
            height: 0.0,
            left: 0.0,
            top: 0.0,
            advance: self.font.as_scaled(RASTER_PX).h_advance(id),
        }
    }

    fn rasterize(&mut self, c: char) -> Option<Glyph> {
        let scaled = self.font.as_scaled(RASTER_PX);
        let id = self.font.glyph_id(c);
        let advance = scaled.h_advance(id);
        let glyph = id.with_scale_and_position(RASTER_PX, ab_glyph::point(0.0, 0.0));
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
        if self.cursor_y + h + PAD > ATLAS_SIZE {
            self.pixels.fill(0);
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
    pub scale: f32,
}

pub(crate) struct Layout {
    pub glyphs: Vec<Placed>,
    pub width: f32,
    pub height: f32,
}

/// 줄바꿈(\n, 최대 폭)을 처리해 글자 자리를 정한다
pub(crate) fn layout(
    cache: &mut GlyphCache,
    text: &str,
    size: f32,
    max_width: Option<f32>,
) -> Layout {
    let scale = size / RASTER_PX;
    let line_h = cache.line_height * scale;
    let ascent = cache.ascent * scale;
    let mut glyphs = Vec::new();
    let (mut x, mut line) = (0.0f32, 0usize);
    let mut width = 0.0f32;
    for c in text.chars() {
        if c == '\n' {
            line += 1;
            x = 0.0;
            continue;
        }
        let g = cache.glyph(c);
        let advance = g.advance * scale;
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
            x: x + g.left * scale,
            y: line as f32 * line_h + ascent + g.top * scale,
            scale,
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
