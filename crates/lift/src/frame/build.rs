//! Building a block's frame: its variables at their addresses in L, the
//! instance, the actuals of STRUCT formals and the global DBs.

use super::{
    Absolute, Aggregate, BlockType, Frame, Home, Instance, InstanceAt, InstanceId, Owner, Passing,
    Var,
    layout::{AggregateSlot, ArrayLayout, Content, Slot, Space, bit_address},
    projection::{self, Leaf, Projection, projections},
};
use crate::{
    declare::declare,
    error::{Reason, Unsupported},
    lower::CodeFacts,
    machine::{Callees, DataMember, Kind},
    shape::{array_of, member_shape, string_array, struct_fields},
};
use sclbench_mc7::{
    BlockKind, DataType, Declaration, InstanceBlock, Interface, LocalSlot, MemberSpace,
    MultiInstance, ParamArea, ParamDescriptor, Section, StructMember, TypeShape, Width,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

impl Space {
    /// The slots of `home`, each named by a declaration of the sections
    /// `belongs` accepts.
    pub(super) fn of(
        home: Home,
        slots: Vec<LocalSlot>,
        declarations: &[Declaration],
        belongs: impl Fn(Section) -> bool,
    ) -> Result<Self, Unsupported> {
        let mut space = Space::default();
        for slot in slots {
            let var = declarations
                .iter()
                .position(|d| belongs(d.section) && d.name == slot.name)
                .ok_or(Unsupported::block(Reason::UnknownLocalLayout))?;
            let end = match slot.bit {
                Some(bit) => bit_address(slot.byte, bit) + 1,
                None => bit_address(slot.end, 0),
            };
            space.end = space.end.max(end);
            let slot_at = Slot {
                byte: slot.byte,
                bit: slot.bit,
                var,
            };
            // The instance keeps the pointer to an IN_OUT STRUCT's or
            // ARRAY's actual (oracle lift128 FB 3433).
            if home == Home::Instance
                && Passing::of(BlockType::Fb, &declarations[var]) == Passing::DbPointer
            {
                space.pointers.push(slot_at);
                continue;
            }
            let shape = declarations[var]
                .shape
                .as_ref()
                .map(|shape| Arc::new(shape.clone()));
            // A STRUCT's members are variables of their own.
            if let Some(kind) = held_aggregate(&declarations[var]) {
                space.aggregates.push(AggregateSlot {
                    slot: slot_at,
                    kind,
                    shape,
                });
                continue;
            }
            let base = bit_address(slot.byte, 0);
            match declarations[var]
                .shape
                .as_ref()
                .and_then(|shape| ArrayLayout::of_shape(var, home, base, base, shape))
            {
                Some(array) => space.arrays.push(array),
                None => space.slots.push(slot_at),
            }
        }
        Ok(space)
    }
}

impl<'a> Frame<'a> {
    /// The frame of block `name` of type `block` with interface `iface`
    /// whose code reaches the storage `facts` show. An FC's return value
    /// goes by the FC's name, read or written: `FC3681 := FC3681 + 1`
    /// compiles (oracle lift169h FC 3681), `RET_VAL` does not name it.
    pub(crate) fn of(
        iface: &'a Interface,
        block: BlockType,
        name: &str,
        callees: Callees<'_>,
        facts: &CodeFacts<'_>,
    ) -> Result<Self, Unsupported> {
        let initial = iface
            .initial_values()
            .ok_or(Unsupported::block(Reason::InitialValues))?;
        let declarations = iface.declarations();
        let members = iface.struct_members();
        for (var, declaration) in declarations.iter().enumerate() {
            let instance = iface
                .multi_instance_of(var)
                .filter(|multi| matches!(multi.block.kind, BlockKind::Fb | BlockKind::Sfb))
                .map(|multi| multi.block);
            declare(declaration, instance, block, &members, initial.get(&var))?;
        }
        let locals = iface
            .locals()
            .ok_or(Unsupported::block(Reason::UnknownLocalLayout))?;
        let local = Space::of(Home::Local, locals, declarations, |s| s == Section::Temp)?;
        let mut frame = Frame::bare(iface, block, local)?;
        for var in &mut frame.vars {
            if var.section == Section::Return {
                name.clone_into(&mut var.name);
            }
        }
        if block == BlockType::Fb {
            frame.add_instance(iface, callees)?;
        }
        frame.formals = frame.pointer_formals();
        frame.add_struct_members();
        let typed = frame.typed_uses(&facts.operands, &facts.moves);
        let untyped = facts
            .operands
            .iter()
            .copied()
            .filter(|&operand| {
                Frame::located(operand).is_none_or(|address| !typed.contains_key(&address))
            })
            .collect::<Vec<_>>();
        frame.add_views(&untyped, &facts.lowers, &facts.members);
        frame.add_formal_views(&facts.formal_reaches);
        frame.add_overlay_views(&untyped);
        frame.add_typed_views(&typed);
        for &db in &facts.dbs {
            if let Some(fb) = callees.instance_fb(db) {
                frame.add_instance_db(db, BlockKind::Fb, fb, callees)?;
            } else if let Some(sfb) = callees.instance_sfb(db) {
                frame.add_instance_db(db, BlockKind::Sfb, sfb, callees)?;
            } else if let Some(members) = callees.data_block(db) {
                frame.add_data(db, &members);
            }
        }
        let mut absolutes = facts.absolutes.clone();
        absolutes.extend(actual_absolutes(&facts.calls, callees));
        frame.add_memory(&absolutes, callees)?;
        frame.flag = Some(frame.vars.len());
        frame.vars.push(Var {
            name: "OK".to_owned(),
            ty: DataType::Bool,
            section: Section::Temp,
            owner: Owner::Flag,
        });
        frame.eno = Some(frame.vars.len());
        frame.vars.push(Var {
            name: "ENO".to_owned(),
            ty: DataType::Bool,
            section: Section::Temp,
            owner: Owner::Flag,
        });
        Ok(frame)
    }

    /// The variables of FB `iface`'s instance as its own frame lays them
    /// out, which an instance of it in another block's frame takes over
    /// (`Frame::members`): its formals and statics, the members of its
    /// STRUCTs and the arrays of its elements. Its temporaries are not
    /// laid out, nor are its declarations checked: the block that holds
    /// the instance accesses only what it names.
    fn own_instance(iface: &'a Interface, callees: Callees<'_>) -> Result<Self, Unsupported> {
        let mut frame = Frame::bare(iface, BlockType::Fb, Space::default())?;
        frame.add_instance(iface, callees)?;
        frame.add_struct_members();
        Ok(frame)
    }

    /// A frame of the declarations alone, with `local` as L.
    fn bare(iface: &'a Interface, block: BlockType, local: Space) -> Result<Self, Unsupported> {
        let initial = iface
            .initial_values()
            .ok_or(Unsupported::block(Reason::InitialValues))?;
        let declarations = iface.declarations();
        Ok(Frame {
            declarations,
            members: iface.struct_members(),
            initial,
            scratch_bit: local.end,
            local,
            instance: Space::default(),
            globals: BTreeMap::new(),
            formals: BTreeMap::new(),
            memory: BTreeMap::new(),
            absolutes: Vec::new(),
            vars: declarations
                .iter()
                .map(|declaration| Var {
                    name: declaration.name.clone(),
                    ty: declaration.ty,
                    section: declaration.section,
                    owner: Owner::Block,
                })
                .collect(),
            instances: Vec::new(),
            views: Vec::new(),
            overlay_views: Vec::new(),
            text_views: Vec::new(),
            formal_types: BTreeMap::new(),
            block,
            flag: None,
            eno: None,
        })
    }

    /// The FB's own instance: its formals and statics, and the
    /// multi-instances it embeds.
    fn add_instance(&mut self, iface: &Interface, callees: Callees<'_>) -> Result<(), Unsupported> {
        let (roots, slots) = iface
            .instance()
            .into_iter()
            .partition::<Vec<_>, _>(|slot| self.multi_root(&slot.name, iface).is_some());
        self.instance = Space::of(Home::Instance, slots, self.declarations, |s| {
            s != Section::Temp
        })?;
        for slot in roots {
            self.embed(&slot, iface, callees)?;
        }
        Ok(())
    }

    /// The multi-instance static named `name`.
    fn multi_root(&self, name: &str, iface: &Interface) -> Option<usize> {
        self.declarations
            .iter()
            .position(|d| d.section == Section::Stat && d.name == name)
            .filter(|&var| iface.multi_instance_of(var).is_some())
    }

    /// The members of the multi-instance at `slot`: the formals and statics
    /// of the FB it instantiates, at their places in that FB's instance
    /// moved to the slot (oracle lift18 FB 1792, `u1 : FB 1790` at DI 4:
    /// `T #u1.a` is `T DIW [AR2,P#4.0]`). The record embeds the FB's
    /// entries; they must be what the FB declares, and fill the slot.
    fn embed(
        &mut self,
        slot: &LocalSlot,
        iface: &Interface,
        callees: Callees<'_>,
    ) -> Result<(), Unsupported> {
        let refused = || {
            Unsupported::block(Reason::DeclarationType {
                name: slot.name.clone(),
            })
        };
        let root = self.multi_root(&slot.name, iface).ok_or_else(refused)?;
        let multi = iface.multi_instance_of(root).ok_or_else(refused)?;
        let block = multi.block;
        let callee = callees
            .interface(block.kind, block.number)
            .ok_or(Unsupported::block(Reason::Callee {
                block: block.number,
            }))?;
        let embedded = embeds(multi, &callee).ok_or(Unsupported::block(Reason::InitialValues))?;
        let layout = callee.instance();
        let instance = InstanceId(self.instances.len());
        // An embedded instance takes whole words: FB 1811's last formal, a
        // BOOL at 4.0, ends in byte 5 and the instance takes 6 (lift19h FB
        // 1817). A BOOL's slot ends where it starts.
        let size = layout
            .iter()
            .map(|member| match member.bit {
                Some(_) => member.byte.checked_add(1),
                None => Some(member.end),
            })
            .try_fold(0, |size, end| end.map(|end| end.max(size)))
            .and_then(|end| end.checked_next_multiple_of(2))
            .ok_or_else(refused)?;
        if !embedded || slot.bit.is_some() || slot.end.checked_sub(slot.byte) != Some(size) {
            return Err(refused());
        }
        let space = self.members(
            &callee,
            callees,
            instance,
            &slot.name,
            slot.byte,
            Home::Instance,
        )?;
        self.instance.slots.extend(space.slots);
        self.instance.aggregates.extend(space.aggregates);
        self.instance.arrays.extend(space.arrays);
        self.instance.pointers.extend(space.pointers);
        self.instances.push(Instance {
            block,
            at: InstanceAt::Multi {
                var: root,
                byte: slot.byte,
            },
        });
        Ok(())
    }

    /// A space for the actual of each pointer formal: a STRUCT
    /// starting at its byte 0, to be filled with its members, or an
    /// ARRAY's elements from byte 0.
    fn pointer_formals(&self) -> BTreeMap<usize, Space> {
        self.declarations
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                d.section.is_formal() && Passing::of(self.block, d) == Passing::DbPointer
            })
            .filter_map(|(var, declaration)| {
                let mut space = Space::default();
                let shape = declaration
                    .shape
                    .as_ref()
                    .map(|shape| Arc::new(shape.clone()));
                // An ARRAY OF STRUCT's elements are its members' arrays
                // (`add_element_members`) from the actual's start.
                if let Some(kind) = held_aggregate(declaration) {
                    let slot = Slot {
                        byte: 0,
                        bit: None,
                        var,
                    };
                    space.aggregates.push(AggregateSlot { slot, kind, shape });
                } else {
                    let home = Home::Formal(var);
                    let shape = declaration.shape.as_ref()?;
                    space
                        .arrays
                        .push(ArrayLayout::of_shape(var, home, 0, 0, shape)?);
                }
                Some((var, space))
            })
            .collect()
    }

    /// The members of the STRUCTs the block holds by value, `s.a`, `s[1].b`,
    /// as variables at their addresses in L or the instance, and those of
    /// an FC's STRUCT formals in their actual: scalars and ARRAYs of them.
    /// A STRUCT among them has its members; any other member has no
    /// variable, and an access to it is refused. The members of an ARRAY
    /// OF STRUCT's elements are elements of its member arrays, not
    /// variables of their own, as in a DB: `st[2].val` and `st[k].val` are
    /// one storage.
    fn add_struct_members(&mut self) {
        self.add_element_members();
        let named = self
            .members
            .iter()
            .filter(|member| member.named)
            .cloned()
            .collect::<Vec<_>>();
        for member in named {
            if let Some((home, root_var)) = self.member_space(&member) {
                self.add_member(&member, home, root_var);
            }
        }
    }

    /// Where a declared member of a STRUCT lies: its home, and the
    /// declaration it belongs to; `None` where the block has no place for it.
    fn member_space(&self, member: &StructMember) -> Option<(Home, usize)> {
        let root_var = self
            .declarations
            .iter()
            .position(|d| d.name == member.root)?;
        let home = match (member.space, self.block) {
            (MemberSpace::Local, _) => Home::Local,
            (MemberSpace::Instance, BlockType::Fb) => Home::Instance,
            (MemberSpace::Pointee, _) => Home::Formal(root_var),
            _ => return None,
        };
        Some((home, root_var))
    }

    /// One declared member of a STRUCT as a variable at its place in its
    /// home, or the array it declares; its STRUCTs, STRINGs and
    /// DATE_AND_TIMEs as aggregates.
    fn add_member(&mut self, member: &StructMember, home: Home, root_var: usize) {
        let declared = &self.declarations[root_var];
        let (root_shape, section) = (declared.shape.clone(), declared.section);
        let var = self.vars.len();
        let Some(space) = self.member_home(home) else {
            return;
        };
        let Some(start) = space.aggregate(root_var) else {
            return;
        };
        let start = bit_address(start.slot.byte, 0);
        let shape = root_shape
            .as_ref()
            .and_then(|shape| member_shape(shape, &member.position));
        let bit = bit_address(member.byte, member.bit.unwrap_or(0));
        let array = shape.and_then(|shape| ArrayLayout::of_shape(var, home, bit, start, shape));
        let piece = Piece {
            member,
            var,
            bit,
            shape,
            array,
        };
        if !place(space, &piece) {
            return;
        }
        self.vars.push(Var {
            name: member.path.clone(),
            ty: member.ty,
            section,
            owner: Owner::Member,
        });
    }

    /// The space a home's declarations lie in.
    fn member_home(&mut self, home: Home) -> Option<&mut Space> {
        match home {
            Home::Local => Some(&mut self.local),
            Home::Instance => Some(&mut self.instance),
            Home::Formal(var) => self.formals.get_mut(&var),
            Home::Db(number) => self.globals.get_mut(&number),
            Home::Memory(_) => None,
        }
    }

    /// The members of the elements of the local and static ARRAYs OF
    /// STRUCT, held directly or in a STRUCT, as arrays of their own
    /// ([`projection`]): a pointer to `st[k].val` has the declaration's
    /// address as its displacement (oracle lift45 FB 2450, `DIX [AR1,P#6.0]`,
    /// lift45b FC 2461), `sx.rr[i].aa` that of `sx` (lift47 FB 2481), an
    /// input's that of the input (FB 2480). An ARRAY in an element is laid
    /// out by its elements (FC 2480).
    fn add_element_members(&mut self) {
        let mut homes = vec![(MemberSpace::Local, Home::Local)];
        if self.block == BlockType::Fb {
            homes.push((MemberSpace::Instance, Home::Instance));
        }
        let mut found = Vec::new();
        for (root_var, root) in self.declarations.iter().enumerate() {
            let Some(shape) = root.shape.as_ref().filter(|s| struct_fields(s).is_some()) else {
                continue;
            };
            let pointee = (MemberSpace::Pointee, Home::Formal(root_var));
            for &(space, home) in homes.iter().chain([&pointee]) {
                let Some(start) = self.space(home).and_then(|space| space.aggregate(root_var))
                else {
                    continue;
                };
                // The members of a pointed-to STRUCT are listed too, from
                // its own start (`MemberSpace::Pointee`).
                let members = self.members.iter().filter(|member| {
                    member.named && member.root == root.name && member.space == space
                });
                let leaves = members
                    .flat_map(|member| element_leaves(member, shape))
                    .collect::<Vec<_>>();
                let start = bit_address(start.slot.byte, 0);
                let shape_at = |leaf: &Leaf, up| projection::positional(shape, leaf, up);
                found.extend(
                    projections(&leaves, &shape_at)
                        .into_iter()
                        .map(|projection| PendingProjection {
                            root_var,
                            home,
                            start,
                            projection,
                        }),
                );
            }
        }
        for pending in found {
            let var = self.vars.len();
            let root = &self.declarations[pending.root_var];
            self.vars.push(Var {
                name: pending.projection.name.clone(),
                ty: root.ty,
                section: root.section,
                owner: Owner::Member,
            });
            // The space was found above when the projection was, and
            // nothing removes spaces in between.
            if let Some(space) = self.space_mut(pending.home) {
                space.add_projection(var, pending.home, pending.start, pending.projection);
            }
        }
    }

    /// Instance DB `number` of FB `block`, as the DB's record names it
    /// (lift20 DB 1830: `0a 26 07`, FB 1830): the FB's formals and statics,
    /// `DB1830.q`, at their places in the FB's instance. The DB's actual
    /// values need not be the FB's initial ones; the code does not show them.
    fn add_instance_db(
        &mut self,
        number: u16,
        kind: BlockKind,
        block: u16,
        callees: Callees<'_>,
    ) -> Result<(), Unsupported> {
        let callee = callees
            .interface(kind, block)
            .ok_or(Unsupported::block(Reason::Callee { block }))?;
        let instance = InstanceId(self.instances.len());
        let prefix = format!("DB{number}");
        let space = self.members(&callee, callees, instance, &prefix, 0, Home::Db(number))?;
        self.globals.insert(number, space);
        self.instances.push(Instance {
            block: InstanceBlock {
                kind,
                number: block,
            },
            at: InstanceAt::Db { number },
        });
        Ok(())
    }

    /// Global DB `number`: its scalar members, `DB2070.total`, at their
    /// addresses, its STRUCTs, which a call passes by address, and its
    /// ARRAYs of scalars, whose elements are no variables of their own. A
    /// pointer to an element has displacement 0 and the element's bit
    /// address in the DB as its value: the DB is the declaration holding
    /// the array (oracle lift42 FC 2420: `DBW [AR1,P#0.0]` with the pointer
    /// `(ITD(i) - 1) * 16 + 16` for an ARRAY[1..10] OF INT at byte 2; FC
    /// 2427 for one in a STRUCT). The members of the elements of its
    /// ARRAYs OF STRUCT are arrays the same way ([`projection`]: `DB2480.
    /// tabs[k].arr[i]`, lift47 FC 2480). Any other member has no variable
    /// here, and an access to it is refused.
    fn add_data(&mut self, number: u16, members: &[DataMember]) {
        let home = Home::Db(number);
        let mut space = Space::default();
        self.data_projections(&mut space, home, number, members);
        self.data_arrays(&mut space, home, number, members);
        self.data_slots(&mut space, number, members);
        self.globals.insert(number, space);
    }

    /// The variables of the members of a DB path a projection names,
    /// `DB2480.tabs[k].arr[i]` (see [`projection`]).
    fn data_projections(
        &mut self,
        space: &mut Space,
        home: Home,
        number: u16,
        members: &[DataMember],
    ) {
        let leaves = members
            .iter()
            .filter_map(|member| {
                Some(Leaf {
                    path: member.path.clone(),
                    bit: bit_address(member.byte, member.bit.unwrap_or(0)),
                    content: match member.shape {
                        // A STRING member of an ARRAY OF STRUCT, for the
                        // element a variable index reaches.
                        TypeShape::String { capacity } => Content::Text { capacity },
                        _ => Content::of(member.ty)?,
                    },
                    position: Vec::new(),
                })
            })
            .collect::<Vec<_>>();
        let shapes = members
            .iter()
            .map(|member| (member.path.as_str(), &member.shape))
            .collect::<BTreeMap<_, _>>();
        let shape_at = |leaf: &Leaf, up| data_shape_at(&shapes, leaf, up);
        // The first member of a path, as a search of the list finds it.
        let mut by_path = BTreeMap::new();
        for member in members {
            by_path.entry(member.path.as_str()).or_insert(member);
        }
        for projection in projections(&leaves, &shape_at) {
            let Some(holder) = by_path.get(projection.name.as_str()) else {
                continue;
            };
            let var = self.vars.len();
            self.push_data(number, &holder.path, holder.ty);
            let text = matches!(projection.element, Content::Text { .. });
            space.add_projection(var, home, 0, projection);
            if text && let Some(array) = space.arrays.pop() {
                space.text_arrays.push(array);
            }
        }
    }

    /// The arrays a DB's members declare, and the members of an ARRAY OF
    /// STRUCT's elements.
    fn data_arrays(&mut self, space: &mut Space, home: Home, number: u16, members: &[DataMember]) {
        for member in members {
            let var = self.vars.len();
            let base = bit_address(member.byte, 0);
            // A DB's STRING elements are its listed text members already,
            // which payload copies address (oracle lift373 FC8932); its
            // DATE_AND_TIME elements are an array a pointer indexes too
            // (lift389 FC9835, `DB9833.stamps[idx]`).
            let Some(array) = ArrayLayout::of_shape(var, home, base, 0, &member.shape) else {
                continue;
            };
            if string_array(&member.shape).is_some() {
                space.text_arrays.push(array);
                self.push_data(number, &member.path, member.ty);
                continue;
            }
            if space.covers(&array) {
                continue;
            }
            space.arrays.push(array);
            self.push_data(number, &member.path, member.ty);
        }
    }

    /// The scalar, STRUCT, DATE_AND_TIME and STRING members of a DB.
    fn data_slots(&mut self, space: &mut Space, number: u16, members: &[DataMember]) {
        for member in members {
            let slot = Slot {
                byte: member.byte,
                bit: member.bit,
                var: self.vars.len(),
            };
            let at = bit_address(member.byte, member.bit.unwrap_or(0));
            let element = space.arrays.iter().any(|array| array.holds(at));
            // An ARRAY OF STRUCT is an actual a call passes by its address,
            // as a STRUCT is (oracle lift153h FC 3615, `tb := DB3614.list`).
            let structs = struct_fields(&member.shape).is_some();
            let shape = Arc::new(member.shape.clone());
            match (Kind::of(member.ty), member.ty) {
                (Some(_), _) if !element => space.slots.push(slot),
                (None, DataType::Struct) => space.aggregates.push(AggregateSlot {
                    slot,
                    kind: Aggregate::Struct,
                    shape: Some(shape),
                }),
                (None, DataType::Array) if structs => space.aggregates.push(AggregateSlot {
                    slot,
                    kind: Aggregate::Array,
                    shape: Some(shape),
                }),
                // A DATE_AND_TIME member (oracle lift159 FB 3640).
                (None, DataType::DateAndTime) => space.aggregates.push(AggregateSlot {
                    slot,
                    kind: Aggregate::DateAndTime,
                    shape: Some(shape),
                }),
                // A STRING member (oracle lift191 DB 3755).
                (None, DataType::String) => match member.shape {
                    TypeShape::String { capacity } => space.aggregates.push(AggregateSlot {
                        slot,
                        kind: Aggregate::Text { capacity },
                        shape: Some(shape),
                    }),
                    _ => continue,
                },
                _ => continue,
            }
            self.push_data(number, &member.path, member.ty);
        }
    }

    /// The absolute addresses the code names, each a global variable
    /// (a call may write it) named as SCL writes it, `M1.0`, `MW2`, `PIW256`, of the type of its
    /// width: BOOL, BYTE, WORD or DWORD (oracle lift56 FC 2570-2572). A
    /// BOOL and BYTE can share an address (oracle lift259 FC4011); the
    /// frame retains both typed views for direct accesses. An address its
    /// symbol types otherwise (`INT` for a memory word) has that type
    /// ([`Program::address_type`](crate::Program::address_type)).
    fn add_memory(
        &mut self,
        absolutes: &BTreeSet<Absolute>,
        callees: Callees<'_>,
    ) -> Result<(), Unsupported> {
        for &absolute in absolutes {
            let slot = Slot {
                byte: absolute.byte,
                bit: (absolute.width == Width::Bit).then_some(absolute.bit),
                var: self.vars.len(),
            };
            self.memory
                .entry(absolute.memory)
                .or_default()
                .slots
                .push(slot);
            let (name, ty) = absolute.declared();
            let ty = symbol_type(absolute, callees).unwrap_or(ty);
            self.vars.push(Var {
                name,
                ty,
                section: Section::Stat,
                owner: Owner::Absolute,
            });
            self.absolutes.push((slot.var, absolute));
        }
        Ok(())
    }

    fn push_data(&mut self, number: u16, path: &str, ty: DataType) {
        self.vars.push(Var {
            name: format!("DB{number}.{path}"),
            ty,
            section: Section::Stat,
            owner: Owner::Data,
        });
    }

    /// The variables of `instance`, an instance of FB `callee` starting at
    /// byte `base` of `home`: those of the FB's own instance
    /// (`Frame::own_instance`), named `prefix.member`, at their places moved
    /// by `base`. A STRUCT's members and an ARRAY's elements lie where the
    /// FB has them, so they come along (`u2.qs.v`, `DB2520.arr[i]`). A
    /// multi-instance the FB holds has no members here: its code is the
    /// FB's, and any access to it from here is refused. A scalar of a type
    /// the lifter does not lift refuses the instance.
    fn members(
        &mut self,
        callee: &Interface,
        callees: Callees<'_>,
        instance: InstanceId,
        prefix: &str,
        base: u16,
        home: Home,
    ) -> Result<Space, Unsupported> {
        let own = Frame::own_instance(callee, callees)?;
        let shift = bit_address(base, 0);
        let mut moved = BTreeMap::new();
        let mut space = Space::default();
        Self::adopt_slots(self, &own, (instance, prefix, base), &mut moved, &mut space)?;
        Self::adopt_aggregates(self, &own, (instance, prefix, base), &mut moved, &mut space)?;
        Self::adopt_pointers(self, &own, (instance, prefix, base), &mut moved, &mut space);
        Self::adopt_arrays(
            self,
            &own,
            (instance, prefix, base),
            home,
            shift,
            &mut moved,
            &mut space,
        );
        Ok(space)
    }

    /// The variable of the FB's own `var` in the adopting frame, named
    /// `prefix.member`: one the frame got from an earlier adoption in this
    /// instance, or a new one; none for a member of a nested instance, which
    /// the FB's own code reaches.
    fn adopted(
        frame: &mut Frame<'_>,
        own: &Frame<'_>,
        (instance, prefix, _): (InstanceId, &str, u16),
        moved: &mut BTreeMap<usize, usize>,
        var: usize,
    ) -> Option<usize> {
        let source = &own.vars[var];
        if matches!(source.owner, Owner::Instance { .. }) {
            return None;
        }
        if let Some(&id) = moved.get(&var) {
            return Some(id);
        }
        let (name, ty, section) = (source.name.clone(), source.ty, source.section);
        frame.vars.push(Var {
            name: format!("{prefix}.{name}"),
            ty,
            section,
            owner: Owner::Instance {
                instance,
                formal: name,
            },
        });
        let id = frame.vars.len() - 1;
        moved.insert(var, id);
        Some(id)
    }

    fn refused(prefix: &str, name: &str) -> Unsupported {
        Unsupported::block(Reason::DeclarationType {
            name: format!("{prefix}.{name}"),
        })
    }

    fn moved_slot(slot: &Slot, var: usize, base: u16) -> Option<Slot> {
        Some(Slot {
            byte: slot.byte.checked_add(base)?,
            bit: slot.bit,
            var,
        })
    }

    /// The scalars of the instance.
    fn adopt_slots(
        frame: &mut Frame<'_>,
        own: &Frame<'_>,
        at: (InstanceId, &str, u16),
        moved: &mut BTreeMap<usize, usize>,
        space: &mut Space,
    ) -> Result<(), Unsupported> {
        let (instance, prefix, base) = at;
        for slot in &own.instance.slots {
            if matches!(own.vars[slot.var].owner, Owner::Instance { .. }) {
                continue;
            }
            // An ANY formal is ten bytes the caller builds (any.rs).
            if Kind::of(own.ty(slot.var)).is_none() && !own.is_any(slot.var) {
                return Err(Self::refused(prefix, own.name(slot.var)));
            }
            let Some(var) = Self::adopted(frame, own, (instance, prefix, base), moved, slot.var)
            else {
                continue;
            };
            let slot = Self::moved_slot(slot, var, base)
                .ok_or_else(|| Self::refused(prefix, own.name(slot.var)))?;
            space.slots.push(slot);
        }
        Ok(())
    }

    /// The STRUCTs, STRINGs and DATE_AND_TIMEs of the instance.
    fn adopt_aggregates(
        frame: &mut Frame<'_>,
        own: &Frame<'_>,
        at: (InstanceId, &str, u16),
        moved: &mut BTreeMap<usize, usize>,
        space: &mut Space,
    ) -> Result<(), Unsupported> {
        let (instance, prefix, base) = at;
        for aggregate in &own.instance.aggregates {
            let slot = &aggregate.slot;
            let Some(var) = Self::adopted(frame, own, (instance, prefix, base), moved, slot.var)
            else {
                continue;
            };
            let slot = Self::moved_slot(slot, var, base)
                .ok_or_else(|| Self::refused(prefix, own.name(slot.var)))?;
            space.aggregates.push(AggregateSlot {
                slot,
                kind: aggregate.kind,
                shape: aggregate.shape.clone(),
            });
        }
        Ok(())
    }

    /// The pointers to IN_OUT STRUCTs' and ARRAYs' actuals the caller stores
    /// in the instance (oracle lift130 FB 3457, FC 3459).
    fn adopt_pointers(
        frame: &mut Frame<'_>,
        own: &Frame<'_>,
        at: (InstanceId, &str, u16),
        moved: &mut BTreeMap<usize, usize>,
        space: &mut Space,
    ) {
        let (instance, prefix, base) = at;
        for slot in &own.instance.pointers {
            let slot_var = slot.var;
            let Some(var) = Self::adopted(frame, own, (instance, prefix, base), moved, slot.var)
            else {
                continue;
            };
            let Some(slot) = Self::moved_slot(slot, var, base) else {
                continue;
            };
            space.pointers.push(slot);
            if let Some(ty) = own.formal_type(slot_var) {
                frame.formal_types.insert(var, ty);
            }
        }
    }

    /// The arrays of the instance, at their places in the frame's `home`.
    fn adopt_arrays(
        frame: &mut Frame<'_>,
        own: &Frame<'_>,
        at: (InstanceId, &str, u16),
        home: Home,
        shift: u32,
        moved: &mut BTreeMap<usize, usize>,
        space: &mut Space,
    ) {
        let (instance, prefix, base) = at;
        for array in &own.instance.arrays {
            let Some(var) = Self::adopted(frame, own, (instance, prefix, base), moved, array.var)
            else {
                continue;
            };
            // The declaration holding the array is the instance: a pointer
            // to an element has the instance's start as its displacement
            // and adds the element's bit address in the FB's instance
            // (oracle lift51c FB 2524: `u2.qa[k]`, `u2` at DI 4, `qa` at
            // byte 6 of FB 2521's, is `DIW [AR1,P#4.0]` with `(ITD(k) - 1)
            // * 16 + 48`; FC 2522: `DB2520.arr[i]` at byte 8 is `DBW
            // [AR1,P#0.0]` with `(ITD(i) - 1) * 16 + 64`).
            space.arrays.push(ArrayLayout {
                var,
                home,
                base: array.base + shift,
                root: shift,
                ..array.clone()
            });
        }
    }
}

impl Frame<'_> {
    /// The type the block declares its IN_OUT STRUCT `var` with.
    fn formal_type(&self, var: usize) -> Option<crate::ast::DeclType> {
        let declaration = self.declarations.get(var)?;
        if declaration.section != Section::InOut {
            return None;
        }
        let decl =
            crate::declare::declare(declaration, None, self.block, &self.members, None).ok()?;
        matches!(decl.ty, crate::ast::DeclType::Struct { array: None, .. }).then_some(decl.ty)
    }

    pub(crate) fn formal_type_of(&self, var: usize) -> Option<&crate::ast::DeclType> {
        self.formal_types.get(&var)
    }
}

/// Whether `multi` embeds what `callee` declares: each formal and static
/// in its section with its type, a nested multi-instance as the FB holds
/// it, and the FB's initial values; `None` when the FB's values cannot be read.
/// The members of an ARRAY OF STRUCT's elements projected from the root's
/// start in `home`, found before their variable is added.
struct PendingProjection {
    root_var: usize,
    home: Home,
    start: u32,
    projection: Projection,
}

fn embeds(multi: &MultiInstance, callee: &Interface) -> Option<bool> {
    let initial = callee.initial_values()?;
    let formals = callee
        .declarations()
        .iter()
        .enumerate()
        .filter(|(_, d)| d.section != Section::Temp)
        .collect::<Vec<_>>();
    let same = |member: usize, index: usize, declaration: &Declaration| {
        let entry = &multi.members[member];
        let typed = match callee.multi_instance_of(index) {
            Some(nested) => multi.nested.get(&member) == Some(nested),
            None => entry.shape.is_some() && entry.shape == declaration.shape,
        };
        typed
            && entry.section == declaration.section
            && multi.initial_values.get(&member) == initial.get(&index)
    };
    Some(
        formals.len() == multi.members.len()
            && formals
                .iter()
                .enumerate()
                .all(|(member, &(index, declaration))| same(member, index, declaration)),
    )
}

/// What a member of an element holds: a scalar, a DATE_AND_TIME, or a STRING
/// of the capacity its declared shape gives (the pointer of `st[i].name`
/// is the element's, as any member's; oracle lstc1204b FC36941).
fn member_content(ty: DataType, shape: Option<&TypeShape>) -> Option<Content> {
    match shape {
        Some(&TypeShape::String { capacity }) => Some(Content::Text { capacity }),
        _ => Content::of(ty),
    }
}

/// The scalar leaves of a STRUCT member: the member itself, or the
/// elements of an ARRAY of scalars, which the interface lists as one
/// member, `tabs[1].arr`.
fn element_leaves(member: &StructMember, shape: &TypeShape) -> Vec<Leaf> {
    let bit = bit_address(member.byte, member.bit.unwrap_or(0));
    let declared = member_shape(shape, &member.position);
    if let Some(content) = member_content(member.ty, declared) {
        return vec![Leaf {
            path: member.path.clone(),
            bit,
            content,
            position: member.position.clone(),
        }];
    }
    match member_shape(shape, &member.position).and_then(array_of) {
        Some((kind, dims)) => projection::elements(&member.path, bit, kind, dims, &member.position),
        None => Vec::new(),
    }
}

/// The declared STRUCT a DB member's path names with its last `up` member
/// names dropped (`projection::ShapeAt`): a DB lists each element and each
/// STRUCT on the way under its own path, `sx.rr[2]` and `sx.rr[2].st`.
fn data_shape_at(
    shapes: &BTreeMap<&str, &TypeShape>,
    leaf: &Leaf,
    up: usize,
) -> Option<Arc<TypeShape>> {
    let mut path = leaf.path.as_str();
    for _ in 0..up {
        path = path.rsplit_once('.')?.0;
    }
    let shape = *shapes.get(path)?;
    matches!(shape, TypeShape::Struct(_)).then(|| Arc::new(shape.clone()))
}

/// A STRUCT, an ARRAY OF STRUCT, a DATE_AND_TIME or a STRING, held by its
/// address;
/// any other declaration is none.
fn held_aggregate(declaration: &Declaration) -> Option<Aggregate> {
    if let Some(TypeShape::String { capacity }) = declaration.shape {
        return Some(Aggregate::Text { capacity });
    }
    if declaration.ty == DataType::DateAndTime {
        return Some(Aggregate::DateAndTime);
    }
    let (array, _) = declaration.shape.as_ref().and_then(struct_fields)?;
    Some(match array {
        None => Aggregate::Struct,
        Some(_) => Aggregate::Array,
    })
}

/// The bits, bytes and words of I, Q and M a call passes straight to a
/// formal of a value's type, which the code names nowhere else: `act :=
/// M100.0` is `P#M 100.0` in the list (oracle lift244 FC 3966), as wide
/// as the formal.
fn actual_absolutes(
    calls: &[(BlockKind, u16, &[ParamDescriptor])],
    callees: Callees<'_>,
) -> Vec<Absolute> {
    let mut found = Vec::new();
    for &(kind, number, list) in calls {
        let Some(iface) = callees.interface(kind, number) else {
            continue;
        };
        let formals = iface
            .declarations()
            .iter()
            .filter(|declaration| declaration.section.is_formal());
        for (formal, descriptor) in formals.zip(list) {
            let ParamDescriptor::Pointer { area, bit_address } = *descriptor else {
                continue;
            };
            let memory = match area {
                ParamArea::I => super::Memory::I,
                ParamArea::Q => super::Memory::Q,
                ParamArea::M => super::Memory::M,
                _ => continue,
            };
            let width = match Kind::of(formal.ty) {
                Some(Kind::Bool) => Width::Bit,
                Some(kind) => match kind.value().and_then(|ty| ty.width()) {
                    Some(width) => width,
                    None => continue,
                },
                None => continue,
            };
            let (Ok(byte), Ok(bit)) = (
                u16::try_from(bit_address / 8),
                u8::try_from(bit_address % 8),
            ) else {
                continue;
            };
            if width != Width::Bit && bit != 0 {
                continue;
            }
            found.push(Absolute {
                memory,
                byte,
                bit: if width == Width::Bit { bit } else { 0 },
                width,
            });
        }
    }
    found
}

/// A declared member of a STRUCT as a place in its home: the variable it
/// becomes, its bit address, and the array or the STRUCT its declared shape
/// makes of it.
struct Piece<'m> {
    member: &'m StructMember,
    var: usize,
    bit: u32,
    shape: Option<&'m TypeShape>,
    array: Option<ArrayLayout>,
}

/// Puts `piece` into `space` as a scalar, an array or an aggregate; `false`
/// where the place is taken already and the member gets no variable.
fn place(space: &mut Space, piece: &Piece<'_>) -> bool {
    let Piece {
        member,
        var,
        bit,
        shape,
        array,
    } = piece;
    match (Kind::of(member.ty), array) {
        (Some(_), _) if space.arrays.iter().any(|array| array.holds(*bit)) => false,
        (Some(_), _) => {
            space.slots.push(Slot {
                byte: member.byte,
                bit: member.bit,
                var: *var,
            });
            true
        }
        (None, Some(array)) if space.covers(array) => false,
        (None, Some(array)) => {
            space.arrays.push(array.clone());
            true
        }
        // A STRUCT in a STRUCT is a variable an ANY may name,
        // `s.inner` (oracle lift137 FC 3500), as in a DB.
        // A DATE_AND_TIME in a STRUCT (oracle lift159 FB 3642).
        // STRING members occupy their declared capacity plus the two
        // length bytes (oracle lift362 FC8402).
        (None, None)
            if matches!(
                member.ty,
                DataType::Struct | DataType::DateAndTime | DataType::String
            ) =>
        {
            let kind = match member.ty {
                DataType::Struct => Aggregate::Struct,
                DataType::DateAndTime => Aggregate::DateAndTime,
                DataType::String => match shape {
                    Some(TypeShape::String { capacity }) => Aggregate::Text {
                        capacity: *capacity,
                    },
                    _ => return false,
                },
                _ => return false,
            };
            space.aggregates.push(AggregateSlot {
                slot: Slot {
                    byte: member.byte,
                    bit: None,
                    var: *var,
                },
                kind,
                shape: shape.map(|shape| Arc::new(shape.clone())),
            });
            true
        }
        (None, None) => false,
    }
}

/// The type `absolute`'s symbol gives it, when the program names it and
/// the type is one of its width (`Program::address_type`).
fn symbol_type(absolute: Absolute, callees: Callees<'_>) -> Option<DataType> {
    let address = crate::globals::global_address(absolute);
    callees.address_symbol(address)?;
    callees
        .address_type(address)
        .filter(|&ty| ty != DataType::BlockDb)
        .filter(|&ty| Kind::of(ty).is_some_and(|kind| kind.fits(absolute.width)))
}
