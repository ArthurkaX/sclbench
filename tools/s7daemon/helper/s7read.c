/* s7read32.exe PROJECTDIR OUTDIR ONLY: s7daemon's read-only helper.
   Exports STL sources of blocks (GenerateSource) and source texts (S7Source.Export), or in
   ONLY=META mode reads block/source metadata (SymbolicName, Language, Size, Modified, ConcreteType)
   in one batch COM call without exporting texts.
   ONLY: "" for every block & source, "META" for batch metadata, "@file" for a UTF-8 list file,
   else "program|parent|item" items joined by ';' (item is "B:FC5", "S:name", "Y:" for the
   program's symbol table, or "FC5").
   Writes OUTDIR\index.tsv (UTF-8):
     P  <i> <program> <parent>
     B  <i> <block> <symbol> ok <file> | error <message>
     S  <i> <name> <ext> ok <file> | error <message>
     Y  <i> ok <file> | error <message>   (SymbolTable.Export: the table as SDF)
     BM <i> <block> <symbol> <lang> <size> <modified_hex>
     SM <i> <name> <ext> <ctype> <size> <modified_hex>
   and OUTDIR\progress.txt while it goes, a line per item: generate <done> <total>.
   Nothing is added to STEP 7's project list: a project it does not list is reported. */
#include "s7com.h"

typedef struct { wchar_t name[256], parent[256], item[256]; int is_src, is_sym; } Want;
typedef struct {
  int is_src;
  int program;
  wchar_t name[256], extra[256], file[MAX_PATH];
  IDispatch *obj;
  int ok;
  wchar_t err[1024];
} Row;

static wchar_t *text; static size_t text_n, text_cap;
static void add(const wchar_t *fmt, ...) {
  wchar_t line[4096]; va_list a; va_start(a, fmt); int k = vswprintf(line, 4096, fmt, a); va_end(a);
  if (k < 0) k = 0;
  if (text_n + k + 1 > text_cap) { text_cap = (text_n + k + 1) * 2; text = realloc(text, text_cap * sizeof *text); }
  wcscpy(text + text_n, line); text_n += k;
}

static wchar_t *read_utf8_arg(const wchar_t *arg) {
  if (arg[0] != L'@') return _wcsdup(arg);
  HANDLE h = CreateFileW(arg + 1, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
  if (h == INVALID_HANDLE_VALUE) finish(0, L"cannot read only-file %ls: %lu", arg + 1, GetLastError());
  DWORD sz = GetFileSize(h, NULL);
  if (sz == INVALID_FILE_SIZE || sz > 16 * 1024 * 1024) { CloseHandle(h); finish(0, L"bad only-file %ls", arg + 1); }
  char *buf = malloc(sz + 1); DWORD got = 0;
  if (sz > 0 && !ReadFile(h, buf, sz, &got, NULL)) { CloseHandle(h); free(buf); finish(0, L"read error on %ls", arg + 1); }
  CloseHandle(h); buf[got] = 0;
  int n = MultiByteToWideChar(CP_UTF8, 0, buf, -1, NULL, 0);
  wchar_t *w = malloc((n > 0 ? n : 1) * sizeof(wchar_t));
  if (n > 0) MultiByteToWideChar(CP_UTF8, 0, buf, -1, w, n); else w[0] = 0;
  free(buf);
  return w;
}

static int ends_with_ci(const wchar_t *s, const wchar_t *suf) {
  size_t ls = wcslen(s), lf = wcslen(suf);
  return ls >= lf && !_wcsicmp(s + ls - lf, suf);
}

static const wchar_t *source_ext(IDispatch *x, long ct, int *encrypted) {
  *encrypted = 0;
  if (ct == SOURCE_SCL) return L"scl";
  if (ct == SOURCE_AWL) return L"awl";
  if (ct == SOURCE_SCL_ENC) { *encrypted = 1; return L"scl"; }
  if (ct == SOURCE_AWL_ENC) { *encrypted = 1; return L"awl"; }
  if (num(x, L"IsEncrypted") == 1) { *encrypted = 1; }
  wchar_t fp[MAX_PATH];
  str(x, L"FilePath", fp, MAX_PATH);
  if (ends_with_ci(fp, L".scl")) return L"scl";
  if (ends_with_ci(fp, L".awl")) return L"awl";
  if (ct >= 1122311 && ct <= 1122315) return NULL; /* GRAPH7 / Make / GG / ZG / NET */
  return *encrypted ? L"awl" : NULL;
}

/* Fallback type detection from exported bytes when ConcreteType/FilePath did not decide. */
static const wchar_t *infer_ext_from_file(const wchar_t *file) {
  HANDLE h = CreateFileW(file, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
  if (h == INVALID_HANDLE_VALUE) return L"awl";
  char buf[8192]; DWORD got = 0;
  ReadFile(h, buf, sizeof(buf) - 1, &got, NULL);
  CloseHandle(h);
  buf[got] = 0;
  if (strstr(buf, ":=") || strstr(buf, "{Scl_") || strstr(buf, "{SCL_") || strstr(buf, "END_IF")) return L"scl";
  return L"awl";
}

/* One line per item into OUTDIR\progress.txt, read by s7daemon while this runs (progress.rs):
   appended, so a reader never meets a file half rewritten, and a crash leaves the last count. */
static void progress(int done, int total) {
  wchar_t path[MAX_PATH], line[64];
  swprintf(path, MAX_PATH, L"%ls\\progress.txt", g_out);
  swprintf(line, 64, L"generate\t%d\t%d\n", done, total);
  HANDLE h = CreateFileW(path, FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_ALWAYS, 0, NULL);
  if (h != INVALID_HANDLE_VALUE) { put_utf8(h, line); CloseHandle(h); }
}

int wmain(int argc, wchar_t **argv) {
  if (argc < 4) { fwprintf(stderr, L"usage: s7read32 PROJECTDIR OUTDIR ONLY\n"); return 2; }
  prepare_out(argv[2]);
  check_bits();
  wchar_t osv[32];
  int meta = !wcscmp(argv[3], L"META");
  say(L"gen %ls meta=%d (helper sees Windows %ls)", argv[1], meta, seen_os(osv, 32));

  /* the wanted blocks and sources */
  int nw = 0; Want *want = NULL;
  if (argv[3][0] && !meta) {
    wchar_t *only = read_utf8_arg(argv[3]), *ctx = NULL;
    for (wchar_t *it = wcstok(only, L";\r\n", &ctx); it; it = wcstok(NULL, L";\r\n", &ctx)) {
      if (!it[0]) continue;
      want = realloc(want, (nw + 1) * sizeof *want); Want *w = &want[nw]; memset(w, 0, sizeof *w);
      wchar_t *b1 = wcschr(it, L'|'), *b2 = b1 ? wcschr(b1 + 1, L'|') : NULL;
      if (!b1 || !b2) continue;
      *b1 = 0; *b2 = 0;
      wchar_t *rest = b2 + 1;
      if (!wcsncmp(rest, L"S:", 2)) { w->is_src = 1; rest += 2; }
      else if (!wcsncmp(rest, L"Y:", 2)) { w->is_sym = 1; rest += 2; }
      else if (!wcsncmp(rest, L"B:", 2)) { w->is_src = 0; rest += 2; }
      wcsncpy(w->name, it, 255); wcsncpy(w->parent, b1 + 1, 255); wcsncpy(w->item, rest, 255);
      nw++;
    }
    free(only);
  }

  IDispatch *s7 = create_simatic();
  List hits = find_project(s7, argv[1]);
  if (hits.n == 0) {
    wchar_t user[256] = L"?"; DWORD ul = 256; GetUserNameW(user, &ul);
    finish(0, L"STEP 7 does not list %ls for %ls (open it once in SIMATIC Manager by File > Open > Browse as this user: that adds it to the list)", argv[1], user);
  }
  if (hits.n > 1) finish(0, L"STEP 7 lists %ls %d times", argv[1], hits.n);
  IDispatch *proj = hits.at[0];
  wchar_t pname[256], ppath[MAX_PATH];
  say(L"project %ls (%ls)", str(proj, L"Name", pname, 256), str(proj, L"LogPath", ppath, MAX_PATH));

  List progs = items(obj(proj, L"Programs"));
  if (progs.n == 0) finish(0, L"project %ls has no S7 program", pname);
  Row *rows = NULL; int nr = 0, ok = 0, bad = 0;
  /* the items to go through: the list asked for, else what the folders hold (grows as they open) */
  int total = nw;
  for (int i = 0; i < progs.n; i++) {
    IDispatch *pr = progs.at[i]; wchar_t name[256], parent[256];
    str(pr, L"Name", name, 256); parent_name(pr, pname, parent, 256);
    add(L"P\t%d\t%ls\t%ls\n", i, name, parent);
    int mine_b = 0, mine_s = 0, mine_y = 0;
    for (int k = 0; k < nw; k++) {
      if (!wcscmp(want[k].name, name) && (!want[k].parent[0] || !parent[0] || !wcscmp(want[k].parent, parent))) {
        if (want[k].is_src) mine_s++; else if (want[k].is_sym) mine_y++; else mine_b++;
      }
    }
    if (nw && !mine_b && !mine_s && !mine_y) continue;

    /* the symbol table as SDF: SymbolTable.Export(file) writes the file and opens no window (VM);
       the table has no collection of its symbols to read one by one */
    if (!meta && (!nw || mine_y)) {
      wchar_t file[MAX_PATH]; swprintf(file, MAX_PATH, L"%ls\%d-symbols.sdf", g_out, i);
      IDispatch *table = obj(pr, L"SymbolTable");
      if (!nw) total++;
      if (table && SUCCEEDED(export_source(table, file))) { add(L"Y\t%d\tok\t%ls\n", i, file); ok++; }
      else { add(L"Y\t%d\terror\t%ls\n", i, g_err); bad++; say(L"program %ls: symbols: %ls", name, g_err); }
      progress(ok + bad, total);
      if (table) IDispatch_Release(table);
    }

    if (!nw || mine_b || meta) {
      IDispatch *b = folder(pr, BLOCKS_TYPE, L"Blocks", NULL, L"Bausteine");
      if (!b) { say(L"program %ls: no Blocks folder", name); }
      else {
        List bl = items(obj(b, L"Next"));
        if (!nw && !meta) total += bl.n;
        for (int k = 0; k < bl.n; k++) {
          IDispatch *x = bl.at[k]; wchar_t bn[64];
          str(x, L"Name", bn, 64);
          if (!is_block(bn)) { IDispatch_Release(x); continue; }
          if (nw) {
            int w = 0;
            for (int q = 0; q < nw && !w; q++)
              if (!want[q].is_src && !want[q].is_sym && !wcscmp(want[q].item, bn) && !wcscmp(want[q].name, name) && (!want[q].parent[0] || !parent[0] || !wcscmp(want[q].parent, parent))) w = 1;
            if (!w) { IDispatch_Release(x); continue; }
          }
          wchar_t sym[256];
          str(x, L"SymbolicName", sym, 256);
          if (meta) {
            wchar_t lang[64], mod[32];
            str(x, L"Language", lang, 64);
            long sz = num(x, L"Size");
            date_bits(x, L"Modified", mod, 32);
            add(L"BM\t%d\t%ls\t%ls\t%ls\t%ld\t%ls\n", i, bn, sym, lang, sz, mod);
            ok++;
            IDispatch_Release(x);
            continue;
          }
          rows = realloc(rows, (nr + 1) * sizeof *rows); Row *r = &rows[nr++]; memset(r, 0, sizeof *r);
          r->is_src = 0; r->program = i; r->obj = x; wcsncpy(r->name, bn, 255); wcsncpy(r->extra, sym, 255);
          swprintf(r->file, MAX_PATH, L"%ls\\%d-%ls.awl", g_out, i, bn);
          if (SUCCEEDED(generate(x, r->file))) { r->ok = 1; ok++; }
          else { wcscpy(r->err, g_err); bad++; say(L"%ls: %ls", bn, g_err); }
          progress(ok + bad, total);
          if ((ok + bad) % 50 == 0) say(L"%d items", ok + bad);
        }
      }
    }

    if (!nw || mine_s || meta) {
      IDispatch *sf = folder(pr, SOURCES_TYPE, L"Sources", L"Sources Files", L"Quellen");
      if (!sf) { say(L"program %ls: no Sources folder", name); }
      else {
        List sl = items(obj(sf, L"Next"));
        if (!nw && !meta) total += sl.n;
        int sidx = 0;
        for (int k = 0; k < sl.n; k++) {
          IDispatch *x = sl.at[k]; wchar_t sn[256];
          str(x, L"Name", sn, 256);
          if (!sn[0] || !wcsncmp(sn, L"s7sync_", 7)) { IDispatch_Release(x); continue; }
          if (nw) {
            int w = 0;
            for (int q = 0; q < nw && !w; q++)
              if (want[q].is_src && !wcscmp(want[q].item, sn) && !wcscmp(want[q].name, name) && (!want[q].parent[0] || !parent[0] || !wcscmp(want[q].parent, parent))) w = 1;
            if (!w) { IDispatch_Release(x); continue; }
          }
          long ct = num(x, L"ConcreteType");
          int enc = 0;
          const wchar_t *ext = source_ext(x, ct, &enc);
          if (meta) {
            wchar_t mod[32]; long sz = num(x, L"Size");
            date_bits(x, L"Modified", mod, 32);
            if (ext || ct == -1) {
              add(L"SM\t%d\t%ls\t%ls\t%ld\t%ld\t%ls\n", i, sn, ext ? ext : L"", ct, sz, mod);
              ok++;
            }
            IDispatch_Release(x);
            continue;
          }
          if (ct >= 1122311 && ct <= 1122315) { IDispatch_Release(x); continue; }
          rows = realloc(rows, (nr + 1) * sizeof *rows); Row *r = &rows[nr++]; memset(r, 0, sizeof *r);
          r->is_src = 1; r->program = i; r->obj = x; wcsncpy(r->name, sn, 255);
          wcsncpy(r->extra, ext ? ext : L"tmp", 255);
          sidx++;
          swprintf(r->file, MAX_PATH, L"%ls\\%d-src-%d.%ls", g_out, i, sidx, r->extra);
          if (enc) {
            wcscpy(r->err, L"source is encrypted"); bad++; say(L"source %ls: encrypted", sn);
          } else if (SUCCEEDED(export_source(x, r->file))) {
            if (!ext) wcscpy(r->extra, infer_ext_from_file(r->file));
            r->ok = 1; ok++;
          } else {
            wcscpy(r->err, g_err); bad++; say(L"source %ls: %ls", sn, g_err);
          }
          progress(ok + bad, total);
        }
      }
    }
  }
  if (!meta && bad > 0 && bad <= 50) {
    say(L"%d failed: once more after 5 s", bad);
    Sleep(5000);
    for (int k = 0; k < nr; k++) {
      Row *r = &rows[k];
      if (r->ok) continue;
      if (r->is_src && !wcscmp(r->err, L"source is encrypted")) continue;
      HRESULT hr = r->is_src ? export_source(r->obj, r->file) : generate(r->obj, r->file);
      if (SUCCEEDED(hr)) {
        if (r->is_src && !wcscmp(r->extra, L"tmp")) wcscpy(r->extra, infer_ext_from_file(r->file));
        r->ok = 1; ok++; bad--; say(L"%ls: ok on the second try", r->name);
      } else wcscpy(r->err, g_err);
    }
  }
  for (int k = 0; k < nr; k++) {
    Row *r = &rows[k];
    const wchar_t *kind = r->is_src ? L"S" : L"B";
    if (r->ok) add(L"%ls\t%d\t%ls\t%ls\tok\t%ls\n", kind, r->program, r->name, r->extra, r->file);
    else add(L"%ls\t%d\t%ls\t%ls\terror\t%ls\n", kind, r->program, r->name, r->extra, r->err);
  }
  wchar_t index[MAX_PATH]; swprintf(index, MAX_PATH, L"%ls\\index.tsv", g_out);
  HANDLE h = CreateFileW(index, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
  if (h == INVALID_HANDLE_VALUE) finish(0, L"%ls not written: %lu", index, GetLastError());
  if (text_n) put_utf8(h, text);
  CloseHandle(h);
  finish(1, meta ? L"%d item(s) metadata read" : L"%d source(s) generated/exported, %d failed", ok, bad);
  return 0;
}
