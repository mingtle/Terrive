//! Terrive 엔티티 시스템 (ECS)
//!
//! - 엔티티: 월드에 있는 모든 것(사람, 나무, 물건, 건물)의 번호
//! - 컴포넌트: 엔티티에 붙는 데이터 (위치, 모양, 충돌, ...). `'static` 타입이면 무엇이든 된다.
//! - 리소스: 월드에 하나뿐인 데이터 (시계, 입력, 설정, ...)
//! - 시스템: `fn(&mut World, dt)` 형태의 함수. `Schedule`이 순서대로 실행한다.

mod entity;
mod storage;

use std::any::{Any, TypeId};
use std::collections::HashMap;

use entity::Entities;
pub use entity::Entity;
use storage::AnyStorage;
pub use storage::SparseSet;

#[derive(Default)]
pub struct World {
    entities: Entities,
    storages: HashMap<TypeId, Box<dyn AnyStorage>>,
    resources: HashMap<TypeId, Box<dyn Any>>,
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    // ── 엔티티 ──────────────────────────────────────────

    pub fn spawn(&mut self) -> Entity {
        self.entities.alloc()
    }

    /// 컴포넌트 묶음(튜플)과 함께 생성: `world.spawn_with((Transform::default(), Collider { .. }))`
    pub fn spawn_with<B: Bundle>(&mut self, bundle: B) -> Entity {
        let e = self.spawn();
        bundle.insert_into(self, e);
        e
    }

    /// 엔티티와 붙어 있던 모든 컴포넌트를 지운다.
    pub fn despawn(&mut self, e: Entity) -> bool {
        if !self.entities.free(e) {
            return false;
        }
        for storage in self.storages.values_mut() {
            storage.remove_entity(e);
        }
        true
    }

    pub fn is_alive(&self, e: Entity) -> bool {
        self.entities.is_alive(e)
    }

    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }

    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.entities.iter()
    }

    // ── 컴포넌트 ────────────────────────────────────────

    /// 살아 있지 않은 엔티티면 아무것도 하지 않고 false.
    pub fn insert<T: 'static>(&mut self, e: Entity, component: T) -> bool {
        if !self.entities.is_alive(e) {
            return false;
        }
        self.storage_mut_or_create::<T>().insert(e, component);
        true
    }

    pub fn remove<T: 'static>(&mut self, e: Entity) -> Option<T> {
        self.storage_mut::<T>()?.remove(e)
    }

    pub fn get<T: 'static>(&self, e: Entity) -> Option<&T> {
        self.storage::<T>()?.get(e)
    }

    pub fn get_mut<T: 'static>(&mut self, e: Entity) -> Option<&mut T> {
        self.storage_mut::<T>()?.get_mut(e)
    }

    pub fn has<T: 'static>(&self, e: Entity) -> bool {
        self.get::<T>(e).is_some()
    }

    /// T를 가진 모든 엔티티
    pub fn query<T: 'static>(&self) -> impl Iterator<Item = (Entity, &T)> {
        self.storage::<T>().into_iter().flat_map(|s| s.iter())
    }

    pub fn query_mut<T: 'static>(&mut self) -> impl Iterator<Item = (Entity, &mut T)> {
        self.storage_mut::<T>()
            .into_iter()
            .flat_map(|s| s.iter_mut())
    }

    /// A와 B를 모두 가진 엔티티
    pub fn query2<A: 'static, B: 'static>(&self) -> impl Iterator<Item = (Entity, &A, &B)> {
        let a = self.storage::<A>();
        let b = self.storage::<B>();
        a.zip(b)
            .into_iter()
            .flat_map(|(a, b)| a.iter().filter_map(move |(e, va)| Some((e, va, b.get(e)?))))
    }

    /// A와 B를 모두 가진 엔티티, 둘 다 수정 가능. A와 B는 서로 다른 타입이어야 한다.
    pub fn query2_mut<A: 'static, B: 'static>(
        &mut self,
    ) -> impl Iterator<Item = (Entity, &mut A, &mut B)> {
        assert_ne!(
            TypeId::of::<A>(),
            TypeId::of::<B>(),
            "query2_mut: 같은 컴포넌트를 두 번 빌릴 수 없습니다"
        );
        let [a, b] = self
            .storages
            .get_disjoint_mut([&TypeId::of::<A>(), &TypeId::of::<B>()]);
        let a = a.and_then(|s| s.as_any_mut().downcast_mut::<SparseSet<A>>());
        let b = b.and_then(|s| s.as_any_mut().downcast_mut::<SparseSet<B>>());
        a.zip(b).into_iter().flat_map(|(a, b)| {
            a.iter_mut().filter_map(move |(e, va)| {
                // 같은 엔티티의 B는 한 번만 빌려진다 (엔티티는 순회 중 한 번씩만 등장)
                let vb: *mut B = b.get_mut(e)?;
                Some((e, va, unsafe { &mut *vb }))
            })
        })
    }

    // ── 리소스 ──────────────────────────────────────────

    pub fn insert_resource<R: 'static>(&mut self, resource: R) {
        self.resources.insert(TypeId::of::<R>(), Box::new(resource));
    }

    pub fn remove_resource<R: 'static>(&mut self) -> Option<R> {
        self.resources
            .remove(&TypeId::of::<R>())
            .and_then(|b| b.downcast::<R>().ok())
            .map(|b| *b)
    }

    pub fn try_resource<R: 'static>(&self) -> Option<&R> {
        self.resources.get(&TypeId::of::<R>())?.downcast_ref()
    }

    pub fn try_resource_mut<R: 'static>(&mut self) -> Option<&mut R> {
        self.resources.get_mut(&TypeId::of::<R>())?.downcast_mut()
    }

    /// 없으면 패닉 (반드시 있어야 하는 리소스용)
    pub fn resource<R: 'static>(&self) -> &R {
        self.try_resource()
            .unwrap_or_else(|| panic!("리소스 없음: {}", std::any::type_name::<R>()))
    }

    pub fn resource_mut<R: 'static>(&mut self) -> &mut R {
        self.try_resource_mut()
            .unwrap_or_else(|| panic!("리소스 없음: {}", std::any::type_name::<R>()))
    }

    /// 리소스를 잠시 꺼내 월드와 함께 쓴다 (리소스를 보면서 컴포넌트를 수정할 때).
    pub fn resource_scope<R: 'static, U>(&mut self, f: impl FnOnce(&mut World, &mut R) -> U) -> U {
        let mut r = self
            .remove_resource::<R>()
            .unwrap_or_else(|| panic!("리소스 없음: {}", std::any::type_name::<R>()));
        let out = f(self, &mut r);
        self.insert_resource(r);
        out
    }

    // ── 내부 ────────────────────────────────────────────

    fn storage<T: 'static>(&self) -> Option<&SparseSet<T>> {
        self.storages
            .get(&TypeId::of::<T>())?
            .as_any()
            .downcast_ref()
    }

    fn storage_mut<T: 'static>(&mut self) -> Option<&mut SparseSet<T>> {
        self.storages
            .get_mut(&TypeId::of::<T>())?
            .as_any_mut()
            .downcast_mut()
    }

    fn storage_mut_or_create<T: 'static>(&mut self) -> &mut SparseSet<T> {
        self.storages
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(SparseSet::<T>::default()))
            .as_any_mut()
            .downcast_mut()
            .expect("저장소 타입 불일치")
    }
}

/// 한 번에 붙일 수 있는 컴포넌트 묶음 (최대 8개짜리 튜플)
pub trait Bundle {
    fn insert_into(self, world: &mut World, e: Entity);
}

macro_rules! impl_bundle {
    ($($T:ident),+) => {
        impl<$($T: 'static),+> Bundle for ($($T,)+) {
            #[allow(non_snake_case)]
            fn insert_into(self, world: &mut World, e: Entity) {
                let ($($T,)+) = self;
                $( world.insert(e, $T); )+
            }
        }
    };
}

impl_bundle!(A);
impl_bundle!(A, B);
impl_bundle!(A, B, C);
impl_bundle!(A, B, C, D);
impl_bundle!(A, B, C, D, E);
impl_bundle!(A, B, C, D, E, F);
impl_bundle!(A, B, C, D, E, F, G);
impl_bundle!(A, B, C, D, E, F, G, H);

pub type System = Box<dyn FnMut(&mut World, f32)>;

/// 시스템들을 등록한 순서대로 실행한다.
#[derive(Default)]
pub struct Schedule {
    systems: Vec<(&'static str, System)>,
}

impl Schedule {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, name: &'static str, system: impl FnMut(&mut World, f32) + 'static) {
        self.systems.push((name, Box::new(system)));
    }

    pub fn run(&mut self, world: &mut World, dt: f32) {
        for (_, system) in &mut self.systems {
            system(world, dt);
        }
    }

    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.systems.iter().map(|(n, _)| *n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Clone, Copy)]
    struct Pos(i32);
    #[derive(Debug, PartialEq, Clone, Copy)]
    struct Vel(i32);
    #[derive(Debug, PartialEq)]
    struct Name(&'static str);

    #[test]
    fn spawn_insert_get() {
        let mut w = World::new();
        let e = w.spawn_with((Pos(1), Vel(2)));
        assert_eq!(w.get::<Pos>(e), Some(&Pos(1)));
        assert_eq!(w.get::<Vel>(e), Some(&Vel(2)));
        assert!(!w.has::<Name>(e));
        w.get_mut::<Pos>(e).unwrap().0 = 5;
        assert_eq!(w.get::<Pos>(e), Some(&Pos(5)));
        assert_eq!(w.remove::<Vel>(e), Some(Vel(2)));
        assert!(!w.has::<Vel>(e));
    }

    #[test]
    fn stale_entity_is_rejected() {
        let mut w = World::new();
        let old = w.spawn_with((Pos(1),));
        assert!(w.despawn(old));
        assert!(!w.despawn(old));
        let new = w.spawn_with((Pos(2),));
        assert_eq!(old.index(), new.index(), "번호 재사용");
        assert_ne!(old, new);
        assert_eq!(w.get::<Pos>(old), None);
        assert!(!w.insert(old, Vel(9)));
        assert_eq!(w.get::<Pos>(new), Some(&Pos(2)));
        assert_eq!(w.entity_count(), 1);
    }

    #[test]
    fn swap_remove_keeps_lookup_correct() {
        let mut w = World::new();
        let es: Vec<_> = (0..5).map(|i| w.spawn_with((Pos(i),))).collect();
        w.despawn(es[1]);
        w.despawn(es[0]);
        for (i, e) in es.iter().enumerate().skip(2) {
            assert_eq!(w.get::<Pos>(*e), Some(&Pos(i as i32)));
        }
        assert_eq!(w.query::<Pos>().count(), 3);
    }

    #[test]
    fn queries_join_components() {
        let mut w = World::new();
        let a = w.spawn_with((Pos(0), Vel(1)));
        let _b = w.spawn_with((Pos(10),));
        let c = w.spawn_with((Pos(20), Vel(3)));

        let mut joined: Vec<_> = w.query2::<Pos, Vel>().map(|(e, _, _)| e).collect();
        joined.sort();
        assert_eq!(joined, vec![a, c]);

        for (_, p, v) in w.query2_mut::<Pos, Vel>() {
            p.0 += v.0;
            v.0 = 0;
        }
        assert_eq!(w.get::<Pos>(a), Some(&Pos(1)));
        assert_eq!(w.get::<Pos>(c), Some(&Pos(23)));
        assert_eq!(w.get::<Vel>(c), Some(&Vel(0)));
        assert_eq!(w.query2::<Pos, Name>().count(), 0);
    }

    #[test]
    fn resources_and_schedule() {
        let mut w = World::new();
        w.insert_resource(0u32);
        w.spawn_with((Pos(1),));
        w.spawn_with((Pos(2),));

        let mut s = Schedule::new();
        s.add("count", |w, _| {
            w.resource_scope(|w, n: &mut u32| *n += w.query::<Pos>().count() as u32);
        });
        s.add("move", |w, dt| {
            for (_, p) in w.query_mut::<Pos>() {
                p.0 += dt as i32;
            }
        });
        s.run(&mut w, 1.0);
        s.run(&mut w, 1.0);
        assert_eq!(*w.resource::<u32>(), 4);
        let mut ps: Vec<_> = w.query::<Pos>().map(|(_, p)| p.0).collect();
        ps.sort();
        assert_eq!(ps, vec![3, 4]);
    }

    #[test]
    fn entity_bits_roundtrip() {
        let mut w = World::new();
        let e = w.spawn();
        w.despawn(e);
        let e2 = w.spawn();
        assert_eq!(Entity::from_bits(e2.to_bits()), e2);
    }
}
