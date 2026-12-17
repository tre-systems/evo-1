/// Uniform 2D spatial hash grid for fast nearby-entity queries.
#[derive(Clone, Debug)]
pub struct SpatialGrid {
    pub cell_size: f64,
    pub width: usize,
    pub height: usize,
    pub cells: Vec<Vec<Vec<hecs::Entity>>>,
}

impl SpatialGrid {
    /// Creates a grid covering `canvas_width` by `canvas_height` using cells of `cell_size`.
    pub fn new(canvas_width: f64, canvas_height: f64, cell_size: f64) -> Self {
        let cell_size = if cell_size.is_finite() && cell_size > 0.0 {
            cell_size
        } else {
            50.0
        };
        let safe_width = if canvas_width.is_finite() && canvas_width > 0.0 {
            canvas_width
        } else {
            cell_size
        };
        let safe_height = if canvas_height.is_finite() && canvas_height > 0.0 {
            canvas_height
        } else {
            cell_size
        };

        let width = ((safe_width / cell_size).ceil() as usize).max(1);
        let height = ((safe_height / cell_size).ceil() as usize).max(1);
        let cells = vec![vec![Vec::new(); height]; width];

        Self {
            cell_size,
            width,
            height,
            cells,
        }
    }

    /// Clears all cell buckets while retaining allocated capacity.
    pub fn clear(&mut self) {
        for row in &mut self.cells {
            for cell in row {
                cell.clear();
            }
        }
    }

    /// Maps a world position to clamped grid indices.
    pub fn get_cell(&self, x: f64, y: f64) -> (usize, usize) {
        let safe_x = if x.is_finite() { x } else { 0.0 };
        let safe_y = if y.is_finite() { y } else { 0.0 };
        let grid_x = (safe_x / self.cell_size).floor().max(0.0) as usize;
        let grid_y = (safe_y / self.cell_size).floor().max(0.0) as usize;
        (grid_x.min(self.width - 1), grid_y.min(self.height - 1))
    }

    /// Inserts an entity into the cell containing `(x, y)`.
    pub fn add_entity(&mut self, entity: hecs::Entity, x: f64, y: f64) {
        let (grid_x, grid_y) = self.get_cell(x, y);
        self.cells[grid_x][grid_y].push(entity);
    }

    /// Collects all entities in cells overlapping the square radius around `(x, y)`.
    pub fn get_nearby_entities(&self, x: f64, y: f64, radius: f64) -> Vec<hecs::Entity> {
        let mut entities = Vec::new();
        self.for_each_nearby_entity(x, y, radius, |entity| entities.push(entity));
        entities
    }

    /// Visits every entity in cells overlapping the square radius around `(x, y)`.
    pub fn for_each_nearby_entity<F>(&self, x: f64, y: f64, radius: f64, mut visitor: F)
    where
        F: FnMut(hecs::Entity),
    {
        let safe_radius = if radius.is_finite() && radius >= 0.0 {
            radius
        } else {
            0.0
        };
        let (center_x, center_y) = self.get_cell(x, y);
        let cell_radius = (safe_radius / self.cell_size).ceil() as i32;

        let min_x = (center_x as i32 - cell_radius).max(0) as usize;
        let max_x = ((center_x as i32 + cell_radius).min(self.width as i32 - 1)).max(0) as usize;
        let min_y = (center_y as i32 - cell_radius).max(0) as usize;
        let max_y = ((center_y as i32 + cell_radius).min(self.height as i32 - 1)).max(0) as usize;

        for column in &self.cells[min_x..=max_x] {
            for cell in &column[min_y..=max_y] {
                for &entity in cell {
                    visitor(entity);
                }
            }
        }
    }
}

/// Cache-friendly flat 1D spatial hash grid storing compact `u32` slice indices.
#[derive(Clone, Debug)]
pub struct IndexGrid {
    cell_size: f64,
    inv_cell_size: f64,
    width: usize,
    height: usize,
    cells: Vec<Vec<u32>>,
}

impl IndexGrid {
    pub fn new(canvas_width: f64, canvas_height: f64, cell_size: f64) -> Self {
        let cell_size = if cell_size.is_finite() && cell_size > 0.0 {
            cell_size
        } else {
            50.0
        };
        let safe_width = if canvas_width.is_finite() && canvas_width > 0.0 {
            canvas_width
        } else {
            cell_size
        };
        let safe_height = if canvas_height.is_finite() && canvas_height > 0.0 {
            canvas_height
        } else {
            cell_size
        };

        let width = ((safe_width / cell_size).ceil() as usize).max(1);
        let height = ((safe_height / cell_size).ceil() as usize).max(1);
        let cells = vec![Vec::new(); width * height];

        Self {
            cell_size,
            inv_cell_size: 1.0 / cell_size,
            width,
            height,
            cells,
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        for cell in &mut self.cells {
            cell.clear();
        }
    }

    #[inline]
    fn get_cell(&self, x: f64, y: f64) -> (usize, usize) {
        let gx = if x.is_finite() {
            ((x * self.inv_cell_size).floor().max(0.0) as usize).min(self.width - 1)
        } else {
            0
        };
        let gy = if y.is_finite() {
            ((y * self.inv_cell_size).floor().max(0.0) as usize).min(self.height - 1)
        } else {
            0
        };
        (gx, gy)
    }

    #[inline]
    pub fn add(&mut self, index: u32, x: f64, y: f64) {
        let (gx, gy) = self.get_cell(x, y);
        self.cells[gy * self.width + gx].push(index);
    }

    #[inline]
    pub fn for_each_nearby<F>(&self, x: f64, y: f64, radius: f64, mut visitor: F)
    where
        F: FnMut(u32),
    {
        let safe_radius = if radius.is_finite() && radius >= 0.0 {
            radius
        } else {
            0.0
        };
        let (cx, cy) = self.get_cell(x, y);
        let cell_radius = (safe_radius * self.inv_cell_size).ceil() as i32;

        let min_x = (cx as i32 - cell_radius).max(0) as usize;
        let max_x = ((cx as i32 + cell_radius).min(self.width as i32 - 1)).max(0) as usize;
        let min_y = (cy as i32 - cell_radius).max(0) as usize;
        let max_y = ((cy as i32 + cell_radius).min(self.height as i32 - 1)).max(0) as usize;

        for gy in min_y..=max_y {
            let row_offset = gy * self.width;
            for gx in min_x..=max_x {
                for &idx in &self.cells[row_offset + gx] {
                    visitor(idx);
                }
            }
        }
    }

    #[inline]
    pub fn cell_size(&self) -> f64 {
        self.cell_size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hecs::World;

    #[test]
    fn spatial_grid_clamps_out_of_bounds_and_non_finite_coordinates() {
        let grid = SpatialGrid::new(200.0, 150.0, 50.0);
        assert_eq!(grid.width, 4);
        assert_eq!(grid.height, 3);

        assert_eq!(grid.get_cell(-25.0, -10.0), (0, 0));
        assert_eq!(grid.get_cell(999.0, 999.0), (3, 2));
        assert_eq!(grid.get_cell(f64::NAN, f64::INFINITY), (0, 0));
    }

    #[test]
    fn spatial_grid_returns_cross_cell_neighbors_and_excludes_distant_cells() {
        let mut world = World::new();
        let center = world.spawn(());
        let neighbor = world.spawn(());
        let far = world.spawn(());

        let mut grid = SpatialGrid::new(300.0, 300.0, 50.0);
        grid.add_entity(center, 74.0, 74.0);
        grid.add_entity(neighbor, 102.0, 76.0);
        grid.add_entity(far, 280.0, 280.0);

        let nearby = grid.get_nearby_entities(74.0, 74.0, 40.0);
        assert!(nearby.contains(&center));
        assert!(nearby.contains(&neighbor));
        assert!(!nearby.contains(&far));
    }

    #[test]
    fn spatial_grid_clear_empties_cells_while_keeping_dimensions() {
        let mut world = World::new();
        let entity = world.spawn(());

        let mut grid = SpatialGrid::new(100.0, 100.0, 50.0);
        grid.add_entity(entity, 25.0, 25.0);
        assert_eq!(grid.get_nearby_entities(25.0, 25.0, 20.0).len(), 1);

        grid.clear();
        assert_eq!(grid.width, 2);
        assert_eq!(grid.height, 2);
        assert!(grid.get_nearby_entities(25.0, 25.0, 20.0).is_empty());
    }
}
