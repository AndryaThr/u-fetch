//! Placement des commits en colonnes (« lanes »), façon `git log --graph`.
//!
//! Logique pure (aucune E/S) : calculée dans le cœur, par pages, l'UI ne fait que
//! dessiner les lignes visibles. L'état [`Lanes`] se garde entre deux pages.

/// Segment d'une ligne du graphe. `from` et `to` sont des colonnes ; un segment
/// `top` va du bord haut de la ligne au centre, un segment du bas du centre au bord bas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Edge {
    pub from: u32,
    pub to: u32,
    /// Indice de couleur (la palette est celle du schéma de l'UI).
    pub color: u32,
    /// Vrai : moitié haute de la ligne ; faux : moitié basse.
    pub top: bool,
}

/// Une ligne du graphe : la colonne du commit et les segments à tracer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LaneRow {
    pub column: u32,
    pub color: u32,
    pub edges: Vec<Edge>,
    /// Nombre de colonnes occupées sur la ligne (largeur à dessiner).
    pub width: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Lane {
    /// Commit attendu dans cette colonne.
    commit: String,
    color: u32,
}

/// État du placement entre deux pages de l'historique.
#[derive(Debug, Clone, Default)]
pub struct Lanes {
    lanes: Vec<Option<Lane>>,
    next_color: u32,
}

impl Lanes {
    pub fn new() -> Self {
        Self::default()
    }

    fn color(&mut self) -> u32 {
        let color = self.next_color;
        self.next_color += 1;
        color
    }

    /// Colonne libre la plus à gauche (ou une nouvelle).
    fn free_slot(&mut self) -> usize {
        match self.lanes.iter().position(Option::is_none) {
            Some(index) => index,
            None => {
                self.lanes.push(None);
                self.lanes.len() - 1
            }
        }
    }

    fn width(&self) -> u32 {
        self.lanes
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |index| index as u32 + 1)
    }

    /// Place le commit `id` de parents `parents` (le premier d'abord) et renvoie sa ligne.
    pub fn push(&mut self, id: &str, parents: &[String]) -> LaneRow {
        let waiting = |lane: &Option<Lane>| lane.as_ref().is_some_and(|lane| lane.commit == id);
        let found = self.lanes.iter().position(waiting);
        let column = match found {
            Some(index) => index,
            None => {
                let index = self.free_slot();
                let color = self.color();
                self.lanes[index] = Some(Lane {
                    commit: id.to_owned(),
                    color,
                });
                index
            }
        };
        let color = self.lanes[column].as_ref().map_or(0, |lane| lane.color);
        let mut edges = Vec::new();
        let mut width = self.width();

        // Moitié haute : les colonnes qui attendaient ce commit convergent vers lui,
        // les autres continuent tout droit.
        for (index, lane) in self.lanes.iter().enumerate() {
            let Some(lane) = lane else { continue };
            if lane.commit == id {
                edges.push(Edge {
                    from: index as u32,
                    to: column as u32,
                    color: lane.color,
                    top: true,
                });
            } else {
                edges.push(Edge {
                    from: index as u32,
                    to: index as u32,
                    color: lane.color,
                    top: true,
                });
            }
        }
        // Un commit qui n'était attendu par personne (tête de branche) n'a pas de trait haut.
        if found.is_none() {
            edges.retain(|edge| !(edge.top && edge.from == column as u32));
        }
        for (index, lane) in self.lanes.iter_mut().enumerate() {
            if index != column && lane.as_ref().is_some_and(|lane| lane.commit == id) {
                *lane = None;
            }
        }

        // Moitié basse : la colonne continue vers le premier parent ; les autres
        // parents rejoignent une colonne existante ou en ouvrent une.
        match parents.first() {
            Some(first) => {
                // Le premier parent déjà attendu ailleurs : on le rejoint, la colonne se ferme.
                let elsewhere = self
                    .lanes
                    .iter()
                    .position(|lane| lane.as_ref().is_some_and(|lane| &lane.commit == first));
                match elsewhere {
                    // Attendu plus à droite : cette colonne-ci le reprend, l'autre s'y fond.
                    Some(index) if index > column => {
                        let other = self.lanes[index].take().map_or(color, |l| l.color);
                        self.lanes[column] = Some(Lane {
                            commit: first.clone(),
                            color,
                        });
                        edges.push(Edge {
                            from: column as u32,
                            to: column as u32,
                            color,
                            top: false,
                        });
                        edges.push(Edge {
                            from: index as u32,
                            to: column as u32,
                            color: other,
                            top: false,
                        });
                    }
                    Some(index) if index < column => {
                        let target_color = self.lanes[index].as_ref().map_or(color, |l| l.color);
                        edges.push(Edge {
                            from: column as u32,
                            to: index as u32,
                            color: target_color,
                            top: false,
                        });
                        self.lanes[column] = None;
                    }
                    _ => {
                        self.lanes[column] = Some(Lane {
                            commit: first.clone(),
                            color,
                        });
                        edges.push(Edge {
                            from: column as u32,
                            to: column as u32,
                            color,
                            top: false,
                        });
                    }
                }
            }
            None => self.lanes[column] = None,
        }
        for parent in parents.iter().skip(1) {
            let existing = self
                .lanes
                .iter()
                .position(|lane| lane.as_ref().is_some_and(|lane| &lane.commit == parent));
            let (index, parent_color) = match existing {
                Some(index) => (index, self.lanes[index].as_ref().map_or(0, |l| l.color)),
                None => {
                    let index = self.free_slot();
                    let parent_color = self.color();
                    self.lanes[index] = Some(Lane {
                        commit: parent.clone(),
                        color: parent_color,
                    });
                    (index, parent_color)
                }
            };
            edges.push(Edge {
                from: column as u32,
                to: index as u32,
                color: parent_color,
                top: false,
            });
        }
        // Les colonnes qui ne concernent pas ce commit continuent vers le bas.
        for (index, lane) in self.lanes.iter().enumerate() {
            let Some(lane) = lane else { continue };
            let involved = edges
                .iter()
                .any(|edge| !edge.top && edge.to == index as u32);
            if !involved {
                edges.push(Edge {
                    from: index as u32,
                    to: index as u32,
                    color: lane.color,
                    top: false,
                });
            }
        }
        width = width.max(self.width()).max(column as u32 + 1);
        LaneRow {
            column: column as u32,
            color,
            edges,
            width,
        }
    }
}

/// Lignes du graphe d'une page de commits (`(id, parents)` du plus récent au plus ancien).
pub fn graph_lanes<'a>(
    lanes: &mut Lanes,
    commits: impl IntoIterator<Item = (&'a str, &'a [String])>,
) -> Vec<LaneRow> {
    commits
        .into_iter()
        .map(|(id, parents)| lanes.push(id, parents))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    type Row = (u32, Vec<(u32, u32, bool)>);

    fn run(commits: &[(&str, &[&str])]) -> Vec<Row> {
        let mut lanes = Lanes::new();
        commits
            .iter()
            .map(|(id, parents)| {
                let parents: Vec<String> = parents.iter().map(|p| (*p).to_owned()).collect();
                let row = lanes.push(id, &parents);
                let mut edges: Vec<_> = row
                    .edges
                    .iter()
                    .map(|edge| (edge.from, edge.to, edge.top))
                    .collect();
                edges.sort_unstable();
                (row.column, edges)
            })
            .collect()
    }

    #[test]
    fn linear_history_stays_in_column_zero() {
        let rows = run(&[("c", &["b"]), ("b", &["a"]), ("a", &[])]);
        assert_eq!(
            rows,
            vec![
                (0, vec![(0, 0, false)]),
                (0, vec![(0, 0, false), (0, 0, true)]),
                (0, vec![(0, 0, true)]),
            ]
        );
    }

    #[test]
    fn branch_and_merge() {
        // m fusionne f dans main ; f et b partent de a.
        //   m        (0)
        //   |\
        //   | f      (1)
        //   b |      (0)
        //   |/
        //   a        (0)
        let rows = run(&[("m", &["b", "f"]), ("f", &["a"]), ("b", &["a"]), ("a", &[])]);
        assert_eq!(rows[0], (0, vec![(0, 0, false), (0, 1, false)]));
        assert_eq!(
            rows[1],
            (
                1,
                vec![(0, 0, false), (0, 0, true), (1, 1, false), (1, 1, true)]
            )
        );
        // b continue vers a ; la colonne de f s'y fond (« |/ »).
        assert_eq!(
            rows[2],
            (
                0,
                vec![(0, 0, false), (0, 0, true), (1, 0, false), (1, 1, true)]
            )
        );
        assert_eq!(rows[3], (0, vec![(0, 0, true)]));
    }

    #[test]
    fn octopus_merge_opens_one_column_per_parent() {
        let rows = run(&[
            ("o", &["a", "b", "c"]),
            ("c", &["r"]),
            ("b", &["r"]),
            ("a", &["r"]),
            ("r", &[]),
        ]);
        assert_eq!(
            rows[0],
            (0, vec![(0, 0, false), (0, 1, false), (0, 2, false)])
        );
        assert_eq!(rows[1].0, 2);
        assert_eq!(rows[2].0, 1);
        assert_eq!(rows[3].0, 0);
        // Toutes les colonnes ont convergé sur r : une seule reste.
        let last = &rows[4];
        assert_eq!(last.1.iter().filter(|edge| !edge.2).count(), 0);
    }

    #[test]
    fn pages_continue_with_the_same_state() {
        let mut lanes = Lanes::new();
        let parents = |p: &[&str]| p.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let first = lanes.push("m", &parents(&["b", "f"]));
        let second = lanes.push("f", &parents(&["a"]));
        assert_eq!(first.width, 2);
        assert_eq!(second.column, 1);
    }
}
