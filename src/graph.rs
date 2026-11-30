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

pub fn layout(commits: &[Commit]) -> (Vec<Row>, usize) {
    let mut lanes: Vec<Option<(&str, usize)>> = Vec::new();
    let mut rows = Vec::with_capacity(commits.len());
    let mut next_color = 0;
    let mut width = 0;

    for commit in commits {
        let hash = commit.hash.as_str();
        let expects = |lane: &Option<(&str, usize)>| lane.is_some_and(|(h, _)| h == hash);
        let found = lanes.iter().position(expects);
        let mut segs = Vec::new();

        for (i, lane) in lanes.iter().enumerate() {
            if let Some((h, color)) = *lane {
                let to = if h == hash { found.unwrap_or(i) } else { i };
                segs.push(Seg {
                    from: i,
                    to,
                    lower: false,
                    color,
                });
            }
        }

        let (col, color) = match found {
            Some(i) => (i, lanes[i].map_or(0, |(_, c)| c)),
            None => {
                let i = free_lane(&mut lanes);
                next_color += 1;
                (i, next_color - 1)
            }
        };
        for lane in lanes.iter_mut() {
            if expects(lane) {
                *lane = None;
            }
        }
        for (i, lane) in lanes.iter().enumerate() {
            if let Some((_, c)) = *lane {
                segs.push(Seg {
                    from: i,
                    to: i,
                    lower: true,
                    color: c,
                });
            }
        }

        for (n, parent) in commit.parents.iter().enumerate() {
            if n == 0 && lanes[col].is_none() {
                lanes[col] = Some((parent, color));
                segs.push(Seg {
                    from: col,
                    to: col,
                    lower: true,
                    color,
                });
                continue;
            }
            if let Some(k) = lanes.iter().position(|l| l.is_some_and(|(h, _)| h == parent)) {
                let c = lanes[k].map_or(0, |(_, c)| c);
                segs.push(Seg {
                    from: col,
                    to: k,
                    lower: true,
                    color: c,
                });
                continue;
            }
            let k = free_lane(&mut lanes);
            lanes[k] = Some((parent, next_color));
            segs.push(Seg {
                from: col,
                to: k,
                lower: true,
                color: next_color,
            });
            next_color += 1;
        }

        width = width.max(lanes.len()).max(col + 1);
        while lanes.last().is_some_and(Option::is_none) {
            lanes.pop();
        }
        rows.push(Row { col, color, segs });
    }
    (rows, width)
}

fn free_lane(lanes: &mut Vec<Option<(&str, usize)>>) -> usize {
    lanes.iter().position(Option::is_none).unwrap_or_else(|| {
        lanes.push(None);
        lanes.len() - 1
    })
}
