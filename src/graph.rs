use crate::git::{Commit, Oid};

pub struct Seg {
    pub from: u16,
    pub to: u16,
    pub color: u8,
    pub lower: bool,
    pub dashed: bool,
}

pub struct Row {
    pub col: u16,
    pub color: u8,
    pub segs: Box<[Seg]>,
}

fn seg(from: usize, to: usize, color: usize, lower: bool) -> Seg {
    Seg {
        from: from as u16,
        to: to as u16,
        color: color as u8,
        lower,
        dashed: false,
    }
}

#[derive(Default)]
pub struct Layout {
    lanes: Vec<Option<(Oid, usize)>>,
    next_color: usize,
    pub width: usize,
    pub wip: Option<Oid>,
    pub wip_lane: Option<(usize, usize)>,
}

impl Layout {
    pub fn new(wip: Option<Oid>) -> Self {
        Self { wip, ..Self::default() }
    }

    pub fn extend(&mut self, commits: &[Commit], rows: &mut Vec<Row>) {
        rows.reserve(commits.len());
        for commit in commits {
            let hash = commit.hash;
            let expects = |lane: &Option<(Oid, usize)>| lane.as_ref().is_some_and(|(h, _)| *h == hash);
            let found = self.lanes.iter().position(expects);
            let mut segs = Vec::with_capacity(self.lanes.len() * 2 + 2);

            for (i, lane) in self.lanes.iter().enumerate() {
                if let Some((h, color)) = lane {
                    let to = if *h == hash { found.unwrap_or(i) } else { i };
                    segs.push(seg(i, to, *color, false));
                }
            }

            let (col, color) = match found {
                Some(i) => (i, self.lanes[i].as_ref().map_or(0, |(_, c)| *c)),
                None => {
                    let i = self.free_lane();
                    self.next_color += 1;
                    (i, self.next_color - 1)
                }
            };
            for lane in self.lanes.iter_mut() {
                if expects(lane) {
                    *lane = None;
                }
            }
            for (i, lane) in self.lanes.iter().enumerate() {
                if let Some((_, c)) = lane {
                    segs.push(seg(i, i, *c, true));
                }
            }

            for (n, parent) in commit.parents.iter().enumerate() {
                if n == 0 && self.lanes[col].is_none() {
                    self.lanes[col] = Some((*parent, color));
                    segs.push(seg(col, col, color, true));
                    continue;
                }
                if let Some(k) = self
                    .lanes
                    .iter()
                    .position(|l| l.as_ref().is_some_and(|(h, _)| h == parent))
                {
                    let c = self.lanes[k].as_ref().map_or(0, |(_, c)| *c);
                    segs.push(seg(col, k, c, true));
                    continue;
                }
                let k = self.free_lane();
                self.lanes[k] = Some((*parent, self.next_color));
                segs.push(seg(col, k, self.next_color, true));
                self.next_color += 1;
            }

            self.width = self.width.max(self.lanes.len()).max(col + 1);
            while self.lanes.last().is_some_and(Option::is_none) {
                self.lanes.pop();
            }
            rows.push(Row {
                col: col as u16,
                color: color as u8,
                segs: segs.into_boxed_slice(),
            });
            if self.wip == Some(hash) {
                self.link_wip(rows, col, color);
            }
        }
    }

    fn link_wip(&mut self, rows: &mut [Row], col: usize, color: usize) {
        let last = rows.len() - 1;
        let (above, head) = rows.split_at_mut(last);
        let head = &mut head[0];
        let touches = |s: &Seg| usize::from(s.from) == col || usize::from(s.to) == col;
        let busy = head.segs.iter().any(|s| !s.lower && usize::from(s.from) == col)
            || above
                .iter()
                .any(|r| usize::from(r.col) == col || r.segs.iter().any(touches));
        if busy {
            let shift = |x: &mut u16| {
                if usize::from(*x) >= col {
                    *x += 1;
                }
            };
            for row in above.iter_mut() {
                shift(&mut row.col);
                for seg in row.segs.iter_mut() {
                    shift(&mut seg.from);
                    shift(&mut seg.to);
                }
            }
            for seg in head.segs.iter_mut().filter(|s| !s.lower) {
                shift(&mut seg.from);
            }
            self.width += 1;
        }
        let dashed = |lower| Seg {
            dashed: true,
            ..seg(col, col, color, lower)
        };
        for row in above {
            let mut segs = std::mem::take(&mut row.segs).into_vec();
            segs.extend([dashed(false), dashed(true)]);
            row.segs = segs.into_boxed_slice();
        }
        let mut segs = std::mem::take(&mut head.segs).into_vec();
        segs.push(dashed(false));
        head.segs = segs.into_boxed_slice();
        self.wip_lane = Some((col, color));
    }

    fn free_lane(&mut self) -> usize {
        self.lanes.iter().position(Option::is_none).unwrap_or_else(|| {
            self.lanes.push(None);
            self.lanes.len() - 1
        })
    }
}
