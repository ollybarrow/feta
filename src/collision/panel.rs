//! Bound a self-contact search on one indexed panel. Local fold and
//! manifold checks belong to the caller, including at duplicated rim seams.
use super::{Bounds, Collider, Mesh, Node, Posed, Search};

/// Reject contact between triangles that share no vertex position.
pub(crate) fn check_panel(mesh: &Mesh) -> Result<(), String> {
    let collider = Collider::new(mesh);
    let panel = collider.posed(std::convert::identity);
    let root = panel.bounds.len() - 1;
    let epsilon2 = (32. * f64::EPSILON * panel.bounds[root].magnitude()).powi(2);
    // Bound both an individual panel and the cumulative work of a recipe
    // that splits its triangle allowance over many small panels.
    let mut remaining = (512 * collider.face_count()).min(8_000_000);
    panel.check_pair(root, root, epsilon2, &mut remaining)
}

fn charge(remaining: &mut usize, cost: usize) -> Result<(), String> {
    *remaining = remaining
        .checked_sub(cost)
        .ok_or("panel self-intersection check exceeds budget")?;
    Ok(())
}

impl Posed<'_> {
    fn check_pair(
        &self,
        i: usize,
        j: usize,
        epsilon2: f64,
        remaining: &mut usize,
    ) -> Result<(), String> {
        charge(remaining, 1)?;
        if self.bounds[i].gap2(&self.bounds[j]) > epsilon2 {
            return Ok(());
        }
        let nodes = &self.collider.nodes;
        match (&nodes[i], &nodes[j]) {
            (Node::Branch(a, b), Node::Branch(c, d)) => {
                // On the diagonal only one of the two cross pairs is needed.
                self.check_pair(*a, *c, epsilon2, remaining)?;
                self.check_pair(*a, *d, epsilon2, remaining)?;
                if i != j {
                    self.check_pair(*b, *c, epsilon2, remaining)?;
                }
                self.check_pair(*b, *d, epsilon2, remaining)
            }
            (Node::Branch(a, b), _) => {
                self.check_pair(*a, j, epsilon2, remaining)?;
                self.check_pair(*b, j, epsilon2, remaining)
            }
            (_, Node::Branch(a, b)) => {
                self.check_pair(i, *a, epsilon2, remaining)?;
                self.check_pair(i, *b, epsilon2, remaining)
            }
            (Node::Leaf(left), Node::Leaf(right)) => {
                charge(remaining, left.len() * right.len())?;
                for x in left.clone() {
                    let a = self.face(x);
                    let bounds = Bounds::of(a);
                    for y in right.clone() {
                        if i == j && x >= y {
                            continue;
                        }
                        let b = self.face(y);
                        // Rim normals can require separate indices at one position.
                        if a.iter().any(|p| b.contains(p)) || bounds.gap2(&Bounds::of(b)) > epsilon2
                        {
                            continue;
                        }
                        charge(remaining, 8)?;
                        let mut search = Search {
                            limit2: epsilon2,
                            epsilon2,
                            points: None,
                        };
                        search.triangles(a, b);
                        if search.contact() {
                            return Err(
                                "panel self-intersection between nonadjacent triangles".into()
                            );
                        }
                    }
                }
                Ok(())
            }
        }
    }
}
