//! What the mouse can point at.

use super::*;

impl Play {
    /// The things about, each with the shape the mouse is held against.
    pub(super) fn pickables(&mut self, bodies: &HashMap<u32, (crate::blobshadow::Body, Arc<crate::picking::BodyMesh>)>, sizes: &HashMap<u32, crate::blobshadow::Size>) -> Vec<crate::picking::Pickable> {
        use crate::picking::{Pickable, Shape};
        self.state.read_prop_pick_meshes(&self.db);
        let boxed = crate::prefs::get("BoundingBoxTargeting").is_none_or(|v| v != 0.0);
        let door_of = self.state.door_of();
        let posed: std::collections::HashMap<u32, Arc<crate::picking::PickMesh>> = match self.characters.as_mut() {
            Some(chars) => self.state
                .props
                .iter()
                .filter_map(|(&id, &(mesh, ..))| {
                    let time = prop_pose_time(&self.state, chars, &door_of, id, mesh)?;
                    Some((id, chars.prop_pick_at(mesh, time)?))
                })
                .collect(),
            None => Default::default(),
        };
        let own_sight = self.state.own_sight();
        let size = |kind: u32| match kind {
            0xc75b => (1.0, 2.6),
            DOOR_TYPE => (1.0, 3.0),
            _ => (0.8, 2.2),
        };
        let kind_of = |id: &u32| self.state.types.get(id).copied().unwrap_or(n3::CHARACTER);
        // (an announced object that is also the playfield's own, a door, is pointed at by its table template)
        let table_templates: std::collections::HashMap<(u32, u32), u32> = self.state.table.iter().map(|d| ((d.0, d.1), d.3)).collect();
        let thing = |kind: u32, id: u32, p: &[f32; 3], class: crate::picking::Class| {
            let at = [p[0], p[2], p[1]];
            let (radius, height) = size(kind);
            let shape = match self.state.table_meshes.get(&(kind, id)) {
                Some((mesh, to_mesh, key)) => Shape::Mesh { mesh: posed.get(key).unwrap_or(mesh).clone(), to_mesh: *to_mesh },
                None => match (posed.get(&id), self.state.props.get(&id).filter(|_| id < 0xfe00_0000)) {
                    (Some(mesh), Some(&(_, position, rotation))) => Shape::Mesh { mesh: mesh.clone(), to_mesh: crate::pick_to_mesh(position, rotation) },
                    _ => self.state.prop_pick_shape(id).unwrap_or(Shape::Post { feet: at, radius, height }),
                },
            };
            Pickable { kind, id, at, shape, own: false, class }
        };
        let body = |id: &u32, at: [f32; 3]| match bodies.get(id) {
            Some((b, mesh)) => Shape::Body { to_mesh: crate::picking::invert(&b.place), lo: b.lo, hi: b.hi, mesh: Some(mesh.clone()), boxed },
            None => {
                let (radius, height) = sizes.get(id).map_or((0.5, 1.9), |s| s.pick());
                Shape::Post { feet: at, radius, height }
            }
        };
        self.state
            .objects
            .iter()
            .filter(|(id, _)| crate::picking::item_visible(&self.state.item_sight(**id, table_templates.get(&(kind_of(id), **id)).copied().or_else(|| self.state.item_dynels.get(id).map(|d| d.1))), &own_sight))
            .map(|(id, p)| thing(kind_of(id), *id, p, self.state.pointer_class(kind_of(id), *id, table_templates.get(&(kind_of(id), *id)).copied())))
            // (a table dynel's `Can` its template's)
            .chain(self.state.table.iter().filter(|t| crate::picking::item_visible(&self.state.item_sight(t.1, Some(t.3)), &own_sight)).map(|&(kind, id, p, template, _)| thing(kind, id, &p, if kind == 0x9c52 || kind == 0x9c47 { crate::picking::Class::Nothing } else { crate::picking::Class::Thing { can: template_can(template) } })))
            .chain(self.state.entities.iter().filter(|(id, _)| **id != self.own).map(|(id, (p, _))| {
                let at = [p[0], p[2], p[1]];
                Pickable { kind: kind_of(id), id: *id, at, shape: body(id, at), own: false, class: self.state.pointer_class(kind_of(id), *id, None) }
            }))
            .chain(std::iter::once({
                let at = [self.position[0], self.position[2], self.position[1]];
                Pickable { kind: n3::CHARACTER, id: self.own, at, shape: body(&self.own, at), own: true, class: crate::picking::Class::Own }
            }))
            .collect()
    }
}
