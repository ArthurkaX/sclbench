# integ part notes

Files: 70_01..70_12 (station layer), 90_01 instance DBs, 90_02 OB1, 90_03 OB35/100/80/82/86/121/122, 90_98 doubtful instance DBs, 90_99 doubtful calls (FC313, OB30). About 79 blocks and types, 102 symbols in symbols.tsv.

## Blocks and constructs
- UDT70-73, DB230-233, FC300-313, FB300-322, instance DB300-327, OBs 1, 30, 35, 80, 82, 86, 100, 121, 122.
- Generated statement bodies: deep paths (v.m[i].m..., DBn.member, "Sym".m, Sym.m), IF/ELSIF chains (2,3,4,6+ without ELSE; 2,3,6+ with), CASE with 1,6,8,9,12,13,15,16 branches, FOR, assign := call, conversions in arguments.
- Option lines spread over files (dflt, dbg, lim, ok, noopt); 70_08 has none. KNOW_HOW_PROTECT FB313, variable attributes S7_m_c (FB312), block attribute pragma after the header line (FB322).
- FB-typed statics by number, quoted and unquoted symbol (FB315, FB316); FB call forms in OB1: FB108.DB300, "DiagMgr"."DiagMgrDb", StationLayer.StationLayerDb, Motor.InstMotor.
- FC calls by number with named arguments and by symbol (FC311, FC312).

## Left out and why
- Berger doubt FCs 250-295 and plant FC192-198 beyond FC192/FC198/FC190/FC191 are not called. BLOCK_DB? instance call form: the manual does not allow it.
- any_to_struct / struct_to_any: not produced (expected missing).

## Doubts
- Calls in 90_99 (OB30, FC313): "Sym"."SymDb"(...) inside an FC; FB148/FB149 instance DBs; FB315/316 symbol statics. A failure costs only those blocks.
- Block attribute pragma placement (after the header line) and S7_unit (FB312) are unverified; only S7_m_c is attested.
- KNOW_HOW_PROTECT placed before other attributes per manual text.
- Instance DBs DB302,313,317-327 for doubtful FBs; DB316 for FB322.
- Member names b/x collide with census abbreviations; renamed bv/xv in UDT73 so path shapes count as members.
- FB4/FB11/FB53.. named-argument lists in OB1 written from other parts' headers; a mismatch would show on compile.

## Lint and parse
- scl_lint on all files together: no integ problem except "names a member of DBn" for plant AWL DBs (DB6, 8, 9, 14, 16) that lint cannot see (they live in .awl files).
- source_gate parser: all integ blocks parse. collect.py: lint exit 0. Census coverage: only any_to_struct, struct_to_any missing.

## Wrong blocks in other parts
- berger 60_99_doubts.scl: FC261, FC270, FB242 fail to parse in the gate parser (doubts; expected).
