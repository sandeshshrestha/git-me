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
    wip_open: bool,
}

impl Layout {
    pub fn new(wip: Option<Oid>) -> Self {
        Self {
            lanes: wip.map(|head| vec![Some((head, 0))]).unwrap_or_default(),
            next_color: usize::from(wip.is_some()),
            width: usize::from(wip.is_some()),
            wip,
            wip_open: wip.is_some(),
        }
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
                    segs.push(Seg {
                        dashed: self.wip_open && i == 0,
                        ..seg(i, to, *color, false)
                    });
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
            if self.wip == Some(hash) {
                self.wip_open = false;
            }
            for (i, lane) in self.lanes.iter().enumerate() {
                if let Some((_, c)) = lane {
                    segs.push(Seg {
                        dashed: self.wip_open && i == 0,
                        ..seg(i, i, *c, true)
                    });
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
                    if k == 0 && self.wip_open {
                        self.wip_open = false;
                        for s in segs.iter_mut().filter(|s| s.lower && s.from == 0) {
                            s.dashed = false;
                        }
                    }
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
        }
    }

    fn free_lane(&mut self) -> usize {
        self.lanes.iter().position(Option::is_none).unwrap_or_else(|| {
            self.lanes.push(None);
            self.lanes.len() - 1
        })
    }
}
