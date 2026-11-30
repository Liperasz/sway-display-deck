// pure geometry of the arrangement, in sway layout (logical) pixels

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

impl Align {
    pub fn next(self) -> Align {
        match self {
            Align::Start => Align::Center,
            Align::Center => Align::End,
            Align::End => Align::Start,
        }
    }

    pub fn label(self, side: Side) -> &'static str {
        let horizontal = matches!(side, Side::Above | Side::Below);
        match (self, horizontal) {
            (Align::Start, false) => "top",
            (Align::Center, false) => "middle",
            (Align::End, false) => "bottom",
            (Align::Start, true) => "left",
            (Align::Center, true) => "center",
            (Align::End, true) => "right",
        }
    }
}

// puts rects[i] on one side of all the others, aligned to the one it touches
pub fn place(rects: &mut [Rect], i: usize, side: Side, align: Align) {
    let others: Vec<Rect> = rects
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i)
        .map(|(_, r)| *r)
        .collect();
    if others.is_empty() {
        rects[i].x = 0;
        rects[i].y = 0;
        return;
    }

    // the anchor is the outermost screen on that side, so with 3+ screens it goes to the end
    let rect = rects[i];
    let anchor = match side {
        Side::Right => *others.iter().max_by_key(|r| r.right()).unwrap(),
        Side::Left => *others.iter().min_by_key(|r| r.x).unwrap(),
        Side::Below => *others.iter().max_by_key(|r| r.bottom()).unwrap(),
        Side::Above => *others.iter().min_by_key(|r| r.y).unwrap(),
    };

    let (x, y) = match side {
        Side::Right => (anchor.right(), aligned(anchor.y, anchor.h, rect.h, align)),
        Side::Left => (
            anchor.x - rect.w,
            aligned(anchor.y, anchor.h, rect.h, align),
        ),
        Side::Below => (aligned(anchor.x, anchor.w, rect.w, align), anchor.bottom()),
        Side::Above => (
            aligned(anchor.x, anchor.w, rect.w, align),
            anchor.y - rect.h,
        ),
    };
    rects[i].x = x;
    rects[i].y = y;

    normalize(rects);
}

fn aligned(start: i32, length: i32, own: i32, align: Align) -> i32 {
    match align {
        Align::Start => start,
        Align::Center => start + (length - own) / 2,
        Align::End => start + length - own,
    }
}

// guesses where rects[i] sits relative to its closest neighbour (used before a move or resize)
pub fn relation(rects: &[Rect], i: usize) -> Option<(Side, Align)> {
    let rect = rects[i];
    let center = |r: &Rect| (r.x * 2 + r.w, r.y * 2 + r.h);
    let (cx, cy) = center(&rect);
    let anchor = rects
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i)
        .map(|(_, r)| *r)
        .min_by_key(|r| {
            let (ax, ay) = center(r);
            (ax - cx).abs() as i64 + (ay - cy).abs() as i64
        })?;

    let side = if rect.x >= anchor.right() {
        Side::Right
    } else if rect.right() <= anchor.x {
        Side::Left
    } else if rect.y >= anchor.bottom() {
        Side::Below
    } else {
        Side::Above
    };

    let (start, end, anchor_start, anchor_end) = match side {
        Side::Left | Side::Right => (rect.y, rect.bottom(), anchor.y, anchor.bottom()),
        Side::Above | Side::Below => (rect.x, rect.right(), anchor.x, anchor.right()),
    };
    let align = if start == anchor_start {
        Align::Start
    } else if end == anchor_end {
        Align::End
    } else if (start + end - anchor_start - anchor_end).abs() <= 1 {
        Align::Center
    } else {
        Align::Start
    };

    Some((side, align))
}

// changes the size of rects[i] and pushes the screens after it, so nothing overlaps
pub fn resize(rects: &mut [Rect], i: usize, w: i32, h: i32) {
    let old = rects[i];
    let keep = relation(rects, i);
    let (dw, dh) = (w - old.w, h - old.h);

    for (j, rect) in rects.iter_mut().enumerate() {
        if j == i {
            continue;
        }
        if rect.x >= old.right() {
            rect.x += dw;
        }
        if rect.y >= old.bottom() {
            rect.y += dh;
        }
    }
    rects[i].w = w;
    rects[i].h = h;

    // keeps the same side and alignment it had before (e.g. still centered below the laptop)
    if let Some((side, align)) = keep {
        place(rects, i, side, align);
    }
    normalize(rects);
}

// moves everything so the top-left corner of the layout is 0,0 (sway also works with negatives)
pub fn normalize(rects: &mut [Rect]) {
    let Some(min_x) = rects.iter().map(|r| r.x).min() else {
        return;
    };
    let min_y = rects.iter().map(|r| r.y).min().unwrap_or(0);

    for rect in rects.iter_mut() {
        rect.x -= min_x;
        rect.y -= min_y;
    }
}

pub fn has_overlap(rects: &[Rect]) -> bool {
    rects
        .iter()
        .enumerate()
        .any(|(i, a)| rects[i + 1..].iter().any(|b| a.intersects(b)))
}

// a screen not touching any other leaves a gap the cursor cannot cross
pub fn has_gap(rects: &[Rect]) -> bool {
    if rects.len() < 2 {
        return false;
    }

    let touches = |a: &Rect, b: &Rect| {
        let vertical_edge =
            (a.right() == b.x || b.right() == a.x) && a.y < b.bottom() && b.y < a.bottom();
        let horizontal_edge =
            (a.bottom() == b.y || b.bottom() == a.y) && a.x < b.right() && b.x < a.right();
        vertical_edge || horizontal_edge || a.intersects(b)
    };

    // flood fill from the first screen; any screen not reached is detached
    let mut reached = vec![false; rects.len()];
    let mut stack = vec![0];
    reached[0] = true;
    while let Some(i) = stack.pop() {
        for j in 0..rects.len() {
            if !reached[j] && touches(&rects[i], &rects[j]) {
                reached[j] = true;
                stack.push(j);
            }
        }
    }

    reached.iter().any(|r| !r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn place_right_aligned_top() {
        let mut rects = vec![r(0, 0, 1920, 1080), r(0, 0, 2560, 1440)];
        place(&mut rects, 1, Side::Right, Align::Start);
        assert_eq!(rects, vec![r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440)]);
    }

    #[test]
    fn place_left_normalizes_to_zero() {
        let mut rects = vec![r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440)];
        place(&mut rects, 1, Side::Left, Align::End);
        assert_eq!(rects, vec![r(2560, 360, 1920, 1080), r(0, 0, 2560, 1440)]);
    }

    #[test]
    fn place_above_centered() {
        let mut rects = vec![r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440)];
        place(&mut rects, 1, Side::Above, Align::Center);
        assert_eq!(rects, vec![r(320, 1440, 1920, 1080), r(0, 0, 2560, 1440)]);
    }

    #[test]
    fn place_alone_goes_to_origin() {
        let mut rects = vec![r(500, 300, 1920, 1080)];
        place(&mut rects, 0, Side::Right, Align::Start);
        assert_eq!(rects, vec![r(0, 0, 1920, 1080)]);
    }

    #[test]
    fn relation_detects_side_and_align() {
        let rects = vec![r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440)];
        assert_eq!(relation(&rects, 1), Some((Side::Right, Align::Start)));

        let rects = vec![r(320, 1440, 1920, 1080), r(0, 0, 2560, 1440)];
        assert_eq!(relation(&rects, 1), Some((Side::Above, Align::Center)));
        assert_eq!(relation(&rects, 0), Some((Side::Below, Align::Center)));

        let rects = vec![r(0, 360, 1920, 1080), r(1920, 0, 2560, 1440)];
        assert_eq!(relation(&rects, 0), Some((Side::Left, Align::End)));
    }

    #[test]
    fn resize_left_screen_pushes_right_one() {
        let mut rects = vec![r(0, 0, 1920, 1080), r(1920, 0, 3840, 2160)];
        resize(&mut rects, 0, 1536, 864);
        assert_eq!(rects, vec![r(0, 0, 1536, 864), r(1536, 0, 3840, 2160)]);
    }

    #[test]
    fn resize_keeps_alignment() {
        let mut rects = vec![r(0, 0, 1920, 1080), r(1920, 0, 3840, 2160)];
        resize(&mut rects, 1, 2560, 1440);
        assert_eq!(rects, vec![r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440)]);
    }

    #[test]
    fn overlap_and_gap_detection() {
        assert!(!has_overlap(&[r(0, 0, 10, 10), r(10, 0, 10, 10)]));
        assert!(has_overlap(&[r(0, 0, 10, 10), r(5, 5, 10, 10)]));

        assert!(!has_gap(&[r(0, 0, 10, 10), r(10, 0, 10, 10)]));
        assert!(has_gap(&[r(0, 0, 10, 10), r(11, 0, 10, 10)]));
        // touching only at a corner does not let the cursor through
        assert!(has_gap(&[r(0, 0, 10, 10), r(10, 10, 10, 10)]));
    }
}
