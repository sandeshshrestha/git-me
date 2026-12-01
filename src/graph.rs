use crate::git::Commit;

pub struct Seg {
    pub from: usize,
    pub to: usize,
    pub lower: bool,
    pub color: usize,
}

pub struct Row {
    pub col: usize,
    pub color: usize,
    pub segs: Vec<Seg>,
}

#[derive(Default)]
pub struct Layout {
    lanes: Vec<Option<(String, usize)>>,
    next_color: usize,
    pub width: usize,
}

impl Layout {
    pub fn extend(&mut self, commits: &[Commit], rows: &mut Vec<Row>) {
        rows.reserve(commits.len());
        for commit in commits {
            let hash = commit.hash.as_str();
            let expects = |lane: &Option<(String, usize)>| lane.as_ref().is_some_and(|(h, _)| h == hash);
            let found = self.lanes.iter().position(expects);
            let mut segs = Vec::new();

            for (i, lane) in self.lanes.iter().enumerate() {
                if let Some((h, color)) = lane {
                    let to = if h == hash { found.unwrap_or(i) } else { i };
                    segs.push(Seg {
                        from: i,
                        to,
                        lower: false,
                        color: *color,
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
            for (i, lane) in self.lanes.iter().enumerate() {
                if let Some((_, c)) = lane {
                    segs.push(Seg {
                        from: i,
                        to: i,
                        lower: true,
                        color: *c,
                    });
                }
            }

            for (n, parent) in commit.parents.iter().enumerate() {
                if n == 0 && self.lanes[col].is_none() {
                    self.lanes[col] = Some((parent.clone(), color));
                    segs.push(Seg {
                        from: col,
                        to: col,
                        lower: true,
                        color,
                    });
                    continue;
                }
                if let Some(k) = self
                    .lanes
                    .iter()
                    .position(|l| l.as_ref().is_some_and(|(h, _)| h == parent))
                {
                    let c = self.lanes[k].as_ref().map_or(0, |(_, c)| *c);
                    segs.push(Seg {
                        from: col,
                        to: k,
                        lower: true,
                        color: c,
                    });
                    continue;
                }
                let k = self.free_lane();
                self.lanes[k] = Some((parent.clone(), self.next_color));
                segs.push(Seg {
                    from: col,
                    to: k,
                    lower: true,
                    color: self.next_color,
                });
                self.next_color += 1;
            }

            self.width = self.width.max(self.lanes.len()).max(col + 1);
            while self.lanes.last().is_some_and(Option::is_none) {
                self.lanes.pop();
            }
            rows.push(Row { col, color, segs });
        }
    }

    fn free_lane(&mut self) -> usize {
        self.lanes.iter().position(Option::is_none).unwrap_or_else(|| {
            self.lanes.push(None);
            self.lanes.len() - 1
        })
    }
}
