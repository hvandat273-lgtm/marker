//! Hình học trang thuần dữ liệu (bản Rust của `geometry.py`).
//!
//! Toạ độ theo hệ trang hiển thị: gốc trên-trái, trục y đi xuống, đơn vị point.
//! `a & b` là phần giao (rời nhau → hình rỗng), `a | b` là hình bao (hình rỗng không
//! làm thay đổi hình còn lại), `+ (dx0, dy0, dx1, dy1)` cộng từng cạnh.

use std::ops::{Add, BitAnd, BitOr};

pub type BBox = [f64; 4];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Rect { x0, y0, x1, y1 }
    }

    pub fn from_bbox(b: BBox) -> Self {
        Rect::new(b[0], b[1], b[2], b[3])
    }

    pub fn bbox(&self) -> BBox {
        [self.x0, self.y0, self.x1, self.y1]
    }

    pub fn width(&self) -> f64 {
        (self.x1 - self.x0).max(0.0)
    }

    pub fn height(&self) -> f64 {
        (self.y1 - self.y0).max(0.0)
    }

    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub fn get_area(&self) -> f64 {
        self.width() * self.height()
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        !(*self & *other).is_empty()
    }
}

impl BitAnd for Rect {
    type Output = Rect;

    fn bitand(self, other: Rect) -> Rect {
        let result = Rect::new(self.x0.max(other.x0), self.y0.max(other.y0), self.x1.min(other.x1), self.y1.min(other.y1));
        if result.is_empty() {
            Rect::default()
        } else {
            result
        }
    }
}

impl BitOr for Rect {
    type Output = Rect;

    fn bitor(self, other: Rect) -> Rect {
        if other.is_empty() {
            return self;
        }
        if self.is_empty() {
            return other;
        }
        Rect::new(self.x0.min(other.x0), self.y0.min(other.y0), self.x1.max(other.x1), self.y1.max(other.y1))
    }
}

impl Add<[f64; 4]> for Rect {
    type Output = Rect;

    fn add(self, delta: [f64; 4]) -> Rect {
        Rect::new(self.x0 + delta[0], self.y0 + delta[1], self.x1 + delta[2], self.y1 + delta[3])
    }
}

/// Diện tích hình chữ nhật từ bbox thô, không âm.
pub fn bbox_area(b: &BBox) -> f64 {
    (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0)
}
