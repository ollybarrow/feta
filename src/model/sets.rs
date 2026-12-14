//! Disjoint sets for grouping indexed vertices into connected islands.
pub(crate) struct Sets(Vec<u32>);
impl Sets {
    pub(crate) fn new(vertices: usize) -> Self {
        Self((0..vertices as u32).collect())
    }

    pub(crate) fn root(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            let parent = self.0[i as usize];
            self.0[i as usize] = self.0[parent as usize];
            i = parent;
        }
        i
    }
    pub(crate) fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b) as usize] = a.min(b);
    }
}
