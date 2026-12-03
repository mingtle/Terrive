//! 컴포넌트 저장소: 희소 집합(sparse set).
//! 데이터는 빈틈 없이 붙어 있어 순회가 빠르고, 엔티티 번호로 바로 찾을 수 있다.

use std::any::Any;

use super::Entity;

const EMPTY: u32 = u32::MAX;

pub(crate) trait AnyStorage {
    fn remove_entity(&mut self, e: Entity);
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

pub struct SparseSet<T> {
    /// 엔티티 번호 → data 위치
    sparse: Vec<u32>,
    entities: Vec<Entity>,
    data: Vec<T>,
}

impl<T> Default for SparseSet<T> {
    fn default() -> Self {
        Self {
            sparse: Vec::new(),
            entities: Vec::new(),
            data: Vec::new(),
        }
    }
}

impl<T> SparseSet<T> {
    fn slot(&self, e: Entity) -> Option<usize> {
        let d = *self.sparse.get(e.index() as usize)?;
        (d != EMPTY && self.entities[d as usize] == e).then_some(d as usize)
    }

    /// 이미 있으면 교체하고 이전 값을 돌려준다.
    pub fn insert(&mut self, e: Entity, value: T) -> Option<T> {
        if let Some(d) = self.slot(e) {
            return Some(std::mem::replace(&mut self.data[d], value));
        }
        let i = e.index() as usize;
        if i >= self.sparse.len() {
            self.sparse.resize(i + 1, EMPTY);
        }
        self.sparse[i] = self.data.len() as u32;
        self.entities.push(e);
        self.data.push(value);
        None
    }

    pub fn remove(&mut self, e: Entity) -> Option<T> {
        let d = self.slot(e)?;
        let last = self.data.len() - 1;
        if d != last {
            let moved = self.entities[last];
            self.sparse[moved.index() as usize] = d as u32;
        }
        self.sparse[e.index() as usize] = EMPTY;
        self.entities.swap_remove(d);
        Some(self.data.swap_remove(d))
    }

    pub fn get(&self, e: Entity) -> Option<&T> {
        self.slot(e).map(|d| &self.data[d])
    }

    pub fn get_mut(&mut self, e: Entity) -> Option<&mut T> {
        self.slot(e).map(|d| &mut self.data[d])
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (Entity, &T)> {
        self.entities.iter().copied().zip(self.data.iter())
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Entity, &mut T)> {
        self.entities.iter().copied().zip(self.data.iter_mut())
    }
}

impl<T: 'static> AnyStorage for SparseSet<T> {
    fn remove_entity(&mut self, e: Entity) {
        self.remove(e);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
