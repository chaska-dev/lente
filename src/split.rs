//! How the window is divided when several accounts are on screen, up to four.

/// The most accounts on screen at once.
pub const MAX_PAGES: usize = 4;
/// Stands for a place where the user has not chosen an account yet.
pub const EMPTY: i32 = 0;

/// The sides of a place, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    fn contains(&self, x: f32, y: f32) -> bool {
        (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y)
    }

    /// Whether a point is near the center, away from every side.
    fn is_center(&self, x: f32, y: f32) -> bool {
        let inside =
            |v: f32, from: f32, to: f32| (0.25..0.75).contains(&((v - from) / (to - from)));
        inside(x, self.left, self.right) && inside(y, self.top, self.bottom)
    }

    /// The square of the distance between the centers.
    fn distance(&self, other: &Self) -> f32 {
        let x = self.left + self.right - other.left - other.right;
        let y = self.top + self.bottom - other.top - other.bottom;
        x * x + y * y
    }
}

/// The ways to divide the window. Places are counted from left to right and from top to bottom,
/// except that the whole side of `TwoLeft` comes last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Division {
    #[default]
    One,
    Columns,
    Rows,
    TwoTop,
    TwoBottom,
    TwoLeft,
    TwoRight,
    Grid,
}

impl Division {
    fn places(self) -> usize {
        match self {
            Self::One => 1,
            Self::Columns | Self::Rows => 2,
            Self::TwoTop | Self::TwoBottom | Self::TwoLeft | Self::TwoRight => 3,
            Self::Grid => 4,
        }
    }
}

/// A line between places that the user can move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub vertical: bool,
    /// The line has no width: two of its sides are the same.
    pub rect: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub division: Division,
    /// The account of each place. None is on screen if it is empty.
    pub pages: Vec<i32>,
    /// The place that the controls act on.
    pub active: usize,
    /// Where the vertical and the horizontal lines are.
    pub x: f32,
    pub y: f32,
}

impl Default for Split {
    fn default() -> Self {
        Self { division: Division::One, pages: Vec::new(), active: 0, x: 0.5, y: 0.5 }
    }
}

impl Split {
    /// The account the controls act on.
    pub fn selected(&self) -> Option<i32> {
        self.pages.get(self.active).copied().filter(|id| *id != EMPTY)
    }

    fn position(&self, id: i32) -> Option<usize> {
        self.pages.iter().position(|page| *page == id)
    }

    pub fn contains(&self, id: i32) -> bool {
        self.position(id).is_some()
    }

    /// Goes to an account that is on screen, or opens it in the active place.
    pub fn select(&mut self, id: i32) {
        if let Some(place) = self.position(id) {
            self.active = place;
        } else if let Some(page) = self.pages.get_mut(self.active) {
            *page = id;
        } else {
            *self = Self { pages: vec![id], ..Self::default() };
        }
    }

    pub fn rects(&self) -> Vec<Rect> {
        rects(self.division, self.x, self.y)
    }

    pub fn lines(&self) -> Vec<Line> {
        use Division::*;
        let (x, y) = (self.x, self.y);
        let vertical =
            |top, bottom| Line { vertical: true, rect: Rect { left: x, top, right: x, bottom } };
        let horizontal =
            |left, right| Line { vertical: false, rect: Rect { left, top: y, right, bottom: y } };
        match self.division {
            One => vec![],
            Columns => vec![vertical(0.0, 1.0)],
            Rows => vec![horizontal(0.0, 1.0)],
            TwoTop => vec![vertical(0.0, y), horizontal(0.0, 1.0)],
            TwoBottom => vec![vertical(y, 1.0), horizontal(0.0, 1.0)],
            TwoLeft => vec![vertical(0.0, 1.0), horizontal(0.0, x)],
            TwoRight => vec![vertical(0.0, 1.0), horizontal(x, 1.0)],
            Grid => vec![vertical(0.0, 1.0), horizontal(0.0, 1.0)],
        }
    }

    /// Moves a line. It sticks to the middle, and no place gets too small.
    pub fn move_line(&mut self, vertical: bool, to: f32) {
        let to = if (to - 0.5).abs() < 0.015 { 0.5 } else { to.clamp(0.25, 0.75) };
        *(if vertical { &mut self.x } else { &mut self.y }) = to;
    }

    /// Changes the division for another with as many places.
    pub fn divide(&mut self, division: Division) {
        if division.places() == self.pages.len() {
            *self = Self { division, x: 0.5, y: 0.5, ..self.clone() };
        }
    }

    /// Adds a place without an account, unless there is one or no more fit.
    pub fn add_place(&mut self) {
        if self.pages.is_empty() || self.pages.len() == MAX_PAGES || self.contains(EMPTY) {
            return;
        }
        let (division, place) = match self.division {
            Division::One => (Division::Columns, 1),
            Division::Columns => (Division::TwoRight, 2),
            Division::Rows => (Division::TwoBottom, 2),
            Division::TwoTop | Division::TwoLeft => (Division::Grid, 3),
            Division::TwoBottom => (Division::Grid, 1),
            Division::TwoRight | Division::Grid => (Division::Grid, 2),
        };
        *self = self.with(EMPTY, division, place);
    }

    /// Closes a place. Its neighbors grow to fill it.
    pub fn close(&mut self, place: usize) {
        use Division::*;
        if place >= self.pages.len() {
            return;
        }
        self.division = match (self.division, place) {
            (One | Columns | Rows, _) => One,
            (TwoTop, 2) | (TwoBottom, 0) | (TwoLeft, 0 | 1) | (TwoRight, 1 | 2) => Columns,
            (TwoTop | TwoBottom | TwoLeft | TwoRight, _) => Rows,
            (Grid, 0 | 1) => TwoBottom,
            (Grid, _) => TwoTop,
        };
        self.pages.remove(place);
        if self.active > place || self.active == self.pages.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.pages == [EMPTY] {
            *self = Self::default();
        }
    }

    pub fn close_account(&mut self, id: i32) {
        if let Some(place) = self.position(id) {
            self.close(place);
        }
    }

    /// The division with an account taken to a point. Every point leads somewhere, so the others
    /// can make room for it while it is dragged.
    pub fn drag(&self, id: i32, x: f32, y: f32) -> Self {
        let rects = self.rects();
        let Some(under) = rects.iter().position(|rect| rect.contains(x, y)) else {
            return self.clone();
        };
        let mut split = self.clone();
        split.active = under;
        if let Some(from) = self.position(id) {
            if under == from {
                return split;
            }
            if self.pages.len() == MAX_PAGES || rects[under].is_center(x, y) {
                split.pages.swap(from, under);
                return split;
            }
            split.close(from);
            return split.insert(id, x, y);
        }
        match self.pages.get(under) {
            Some(page) if *page == EMPTY || self.pages.len() == MAX_PAGES => {
                split.pages[under] = id;
                split
            }
            _ => self.insert(id, x, y),
        }
    }

    /// Adds an account next to the side or in the corner closest to a point.
    fn insert(&self, id: i32, x: f32, y: f32) -> Self {
        use Division::*;
        let (right, bottom) = (usize::from(x > 0.5), usize::from(y > 0.5));
        let middle = |v: f32| (0.3..0.7).contains(&v);
        let (division, place) = match self.pages.len() {
            0 => (One, 0),
            1 if (x - 0.5).abs() >= (y - 0.5).abs() => (Columns, right),
            1 => (Rows, bottom),
            // The middle of a side takes that whole side.
            2 if x < 0.16 && middle(y) => (TwoRight, 0),
            2 if x > 0.84 && middle(y) => (TwoLeft, 2),
            2 if y < 0.16 && middle(x) => (TwoBottom, 0),
            2 if y > 0.84 && middle(x) => (TwoTop, 2),
            2 => match (self.division, right, bottom) {
                (Rows, _, 0) => (TwoTop, right),
                (Rows, _, _) => (TwoBottom, 1 + right),
                (_, 0, _) => (TwoLeft, bottom),
                _ => (TwoRight, 1 + bottom),
            },
            _ => (Grid, 2 * bottom + right),
        };
        self.with(id, division, place)
    }

    /// Adds an account in a place of a new division. The others move as little as possible.
    fn with(&self, id: i32, division: Division, place: usize) -> Self {
        let from = self.rects();
        let to = rects(division, self.x, self.y);
        let free: Vec<usize> = (0..to.len()).filter(|index| *index != place).collect();
        let cost = |order: &Vec<usize>| -> f32 {
            order.iter().zip(&from).map(|(place, rect)| to[*place].distance(rect)).sum()
        };
        let order = orders(&free)
            .into_iter()
            .min_by(|a, b| cost(a).total_cmp(&cost(b)))
            .expect("there is at least one order");
        let mut pages = vec![id; to.len()];
        for (page, place) in self.pages.iter().zip(order) {
            pages[place] = *page;
        }
        Self { division, pages, active: place, ..*self }
    }
}

fn rects(division: Division, x: f32, y: f32) -> Vec<Rect> {
    use Division::*;
    let rect = |left, top, right, bottom| Rect { left, top, right, bottom };
    let [top_left, top_right] = [rect(0.0, 0.0, x, y), rect(x, 0.0, 1.0, y)];
    let [bottom_left, bottom_right] = [rect(0.0, y, x, 1.0), rect(x, y, 1.0, 1.0)];
    let [left, right] = [rect(0.0, 0.0, x, 1.0), rect(x, 0.0, 1.0, 1.0)];
    let [top, bottom] = [rect(0.0, 0.0, 1.0, y), rect(0.0, y, 1.0, 1.0)];
    match division {
        One => vec![rect(0.0, 0.0, 1.0, 1.0)],
        Columns => vec![left, right],
        Rows => vec![top, bottom],
        TwoTop => vec![top_left, top_right, bottom],
        TwoBottom => vec![top, bottom_left, bottom_right],
        TwoLeft => vec![top_left, bottom_left, right],
        TwoRight => vec![left, top_right, bottom_right],
        Grid => vec![top_left, top_right, bottom_left, bottom_right],
    }
}

/// Every order of some places.
fn orders(places: &[usize]) -> Vec<Vec<usize>> {
    if places.is_empty() {
        return vec![vec![]];
    }
    let mut all = Vec::new();
    for (index, first) in places.iter().enumerate() {
        let mut rest = places.to_vec();
        rest.remove(index);
        all.extend(orders(&rest).into_iter().map(|order| [vec![*first], order].concat()));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::{Division::*, *};

    const ALL: [Division; 8] = [One, Columns, Rows, TwoTop, TwoBottom, TwoLeft, TwoRight, Grid];

    fn split(division: Division) -> Split {
        let pages = (1..=division.places() as i32).collect();
        Split { division, pages, ..Split::default() }
    }

    fn check(split: &Split) {
        assert_eq!(split.pages.len(), split.division.places(), "{split:?}");
        assert!(split.active < split.pages.len(), "{split:?}");
        let area = |r: &Rect| (r.right - r.left) * (r.bottom - r.top);
        let total: f32 = split.rects().iter().map(area).sum();
        assert!((total - 1.0).abs() < 0.001, "the places fill the window: {split:?}");
        let mut pages = split.pages.clone();
        pages.sort();
        pages.dedup();
        assert_eq!(pages.len(), split.pages.len(), "no account is twice: {split:?}");
    }

    fn points() -> impl Iterator<Item = (f32, f32)> {
        (0..=20).flat_map(|x| (0..=20).map(move |y| (x as f32 / 20.0, y as f32 / 20.0)))
    }

    #[test]
    fn a_new_account_ends_near_the_pointer_and_only_a_full_window_loses_one() {
        for division in ALL {
            for (x, y) in points() {
                let before = split(division);
                let after = before.drag(9, x, y);
                check(&after);
                assert_eq!(after.selected(), Some(9));
                let lost = before.pages.iter().filter(|id| !after.contains(**id)).count();
                assert_eq!(lost, usize::from(division == Grid), "{division:?} {x} {y}");
                if after.division != TwoRight
                    && after.division != TwoLeft
                    && after.division != TwoTop
                    && after.division != TwoBottom
                {
                    let rect = after.rects()[after.active];
                    assert!(rect.contains(x, y), "{division:?} {x} {y} {after:?}");
                }
            }
        }
    }

    #[test]
    fn moving_an_account_never_loses_one() {
        for division in ALL {
            for id in 1..=division.places() as i32 {
                for (x, y) in points() {
                    let after = split(division).drag(id, x, y);
                    check(&after);
                    assert_eq!(after.selected(), Some(id));
                    assert_eq!(after.pages.len(), division.places());
                }
            }
        }
    }

    #[test]
    fn dragging_reaches_every_division() {
        let reached = |from: &[Division]| {
            let mut all: Vec<Division> = Vec::new();
            for division in from {
                all.extend(points().map(|(x, y)| split(*division).drag(9, x, y).division));
            }
            move |division| all.contains(&division)
        };
        let two = reached(&[One]);
        assert!(two(Columns) && two(Rows));
        for from in [Columns, Rows] {
            let three = reached(&[from]);
            assert!(
                [TwoTop, TwoBottom, TwoLeft, TwoRight].into_iter().filter(|d| three(*d)).count()
                    == 4
            );
        }
        // Also by moving one that is already there.
        assert_eq!(split(Columns).drag(2, 0.25, 0.05).division, Rows);
    }

    #[test]
    fn dropping_on_the_center_of_another_swaps_them() {
        assert_eq!(split(Columns).drag(1, 0.75, 0.5).pages, [2, 1]);
        assert_eq!(split(TwoTop).drag(3, 0.25, 0.25).pages, [3, 2, 1]);
        assert_eq!(split(Grid).drag(1, 0.99, 0.99).pages, [4, 2, 3, 1]);
    }

    #[test]
    fn the_others_move_as_little_as_possible() {
        let after = split(Columns).drag(9, 0.1, 0.1);
        assert_eq!((after.division, after.pages), (TwoLeft, vec![9, 1, 2]));
        let after = split(TwoTop).drag(9, 0.9, 0.9);
        assert_eq!((after.division, after.pages), (Grid, vec![1, 2, 3, 9]));
    }

    #[test]
    fn closing_keeps_the_rest_and_the_active_one() {
        for division in ALL {
            for place in 0..division.places() {
                for active in 0..division.places() {
                    let before = Split { active, ..split(division) };
                    let mut after = before.clone();
                    after.close(place);
                    let expected: Vec<i32> =
                        before.pages.iter().copied().filter(|id| *id != place as i32 + 1).collect();
                    assert_eq!(after.pages, expected);
                    if division == One {
                        assert_eq!(after.selected(), None);
                        continue;
                    }
                    check(&after);
                    if active != place {
                        assert_eq!(after.selected(), before.selected());
                    }
                }
            }
        }
    }

    #[test]
    fn an_empty_place_waits_for_an_account() {
        let mut split = Split::default();
        split.add_place();
        assert!(split.pages.is_empty(), "the first account needs no division");
        split.select(1);
        for places in 2..=MAX_PAGES {
            split.add_place();
            check(&split);
            assert_eq!((split.pages.len(), split.selected()), (places, None));
            let before = split.clone();
            split.add_place();
            assert_eq!(split, before, "one empty place at a time");
            split.select(places as i32);
        }
        assert_eq!(split.division, Grid);
        split.select(2);
        assert_eq!(split.selected(), Some(2), "it goes to the one on screen");
        assert_eq!(split.pages.len(), 4);
    }

    #[test]
    fn closing_all_but_the_empty_place_starts_over() {
        let mut split = split(One);
        split.add_place();
        split.close_account(1);
        assert_eq!(split, Split::default());
    }

    #[test]
    fn lines_stick_to_the_middle_and_stop_before_the_edge() {
        let mut split = split(Grid);
        split.move_line(true, 0.51);
        split.move_line(false, 0.99);
        assert_eq!((split.x, split.y), (0.5, 0.75));
        split.divide(Columns);
        assert_eq!(split.division, Grid, "it does not have as many places");
    }
}
