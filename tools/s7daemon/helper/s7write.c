/* s7write32.exe PROJECTDIR OUTDIR PROGRAM PARENT BLOCK FILE SOURCENAME: s7daemon's write helper.
   - BLOCK == "": only puts the project into this user's STEP 7 list (Projects.Add).
   - BLOCK == "SOURCE": replaces SOURCENAME in the program's Sources folder from FILE (.scl/.awl)
     and compiles it; SOURCENAME stays in Sources afterwards.
   - BLOCK == "SYMBOLS": imports FILE (SDF) into the program's symbol table with
     SymbolTable.Import(FILE, SOURCENAME), SOURCENAME the mode: 1 a row of the same name takes the
     file's address, 2 a row at the same address takes the file's name (VM, see symbols.rs). STEP 7
     writes its import log to S7Tmp\sym_imp.txt and opens it in Notepad: the log is copied to
     OUTDIR\sym_imp.txt and the Notepad that opened is closed.
   - BLOCK == "COPY": copies the block SOURCENAME from the S7 program of the same name in the
     project at FILE (FILE "" : any program of the Standard Library, S7libs\stdlib30) into the
     program, over its block of that name, which is removed first (a copy over a block asks in a
     dialog). FILE's project is only read: the original a block goes back from, as
     ops::import_build puts it back.
   - Otherwise (a block like "FC5"): writes one block from an STL source (cp1252) via temporary
     SOURCENAME ("s7sync_<BLOCK>"), removed before and after, also when it does not compile.
   OUTDIR\compile-output.txt is deleted first and written only from the error pane of the editor
   window holding SOURCENAME: an editor window left from an earlier write is not read.
   Never UnattendedServerMode, never Projects.Remove. */
#include "s7com.h"
#include <commctrl.h>
#include <tlhelp32.h>
#include <wctype.h>

static wchar_t g_source[256];

static int ends_with_ci(const wchar_t *s, const wchar_t *suf) {
  size_t ls = wcslen(s), lf = wcslen(suf);
  return ls >= lf && !_wcsicmp(s + ls - lf, suf);
}

/* Removes the source named g_source from the Sources folder (for COPY the block of that name
   from the Blocks folder), if it is there; 0 when it stays (open in an editor). */
static int drop_own(IDispatch *sources) {
  List l = items(obj(sources, L"Next")); wchar_t nm[256]; int ok = 1;
  for (int i = 0; i < l.n; i++) {
    str(l.at[i], L"Name", nm, 256);
    if (wcscmp(nm, g_source)) continue;
    if (SUCCEEDED(call(l.at[i], L"Remove", DISPATCH_METHOD, NULL, 0, NULL))) say(L"removed source %ls", g_source);
    else { say(L"source %ls not removed: %ls", g_source, g_err); ok = 0; }
  }
  return ok;
}

/* Matches a process ID against an executable file name (case-insensitive). */
static int is_exe(DWORD pid, const wchar_t *exe) {
  HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0); PROCESSENTRY32W pe; int hit = 0;
  if (snap == INVALID_HANDLE_VALUE) return 0;
  pe.dwSize = sizeof pe;
  for (BOOL more = Process32FirstW(snap, &pe); more; more = Process32NextW(snap, &pe))
    if (pe.th32ProcessID == pid) { hit = !_wcsicmp(pe.szExeFile, exe); break; }
  CloseHandle(snap);
  return hit;
}

/* The editor Compile() opens for the source being written, by the file's extension: the SCL editor
   for .scl, LAD/STL/FBD (S7kafapx) for .awl, a block's source too. On a compile error S7kafapx keeps
   the source open in an MDI window "<source> -- <project>\<station>\<cpu>", and STEP 7 then refuses
   to remove it ("being processed by another application"): restoring the previous source failed
   (VM, vmtest3), and a library block's s7sync_FC1 stayed in Sources and in the editor (VM, dconf). */
static const wchar_t *g_editor = L"s7sclapx.exe";
static const wchar_t *g_editor_name = L"SCL editor";

typedef struct { DWORD pid[64]; int n; } Pids;

/* The processes of the executable `exe` running now. */
static Pids procs(const wchar_t *exe) {
  Pids p; p.n = 0;
  HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0); PROCESSENTRY32W pe;
  if (snap == INVALID_HANDLE_VALUE) return p;
  pe.dwSize = sizeof pe;
  for (BOOL more = Process32FirstW(snap, &pe); more; more = Process32NextW(snap, &pe))
    if (!_wcsicmp(pe.szExeFile, exe) && p.n < 64) p.pid[p.n++] = pe.th32ProcessID;
  CloseHandle(snap);
  return p;
}

static int has_pid(const Pids *p, DWORD pid) { for (int i = 0; i < p->n; i++) if (p->pid[i] == pid) return 1; return 0; }

/* The editor's main windows; the MDI child titled "<source> -- ...", the main window holding it and
   the visible MDI children of that main window. */
typedef struct { HWND main[8]; int n_main; HWND child, frame; DWORD frame_pid; HWND scanning; } EdWins;

static BOOL CALLBACK ed_child(HWND h, LPARAM l) {
  EdWins *w = (EdWins *)l; wchar_t cls[64], title[512], want[300];
  GetClassNameW(h, cls, 64);
  if (wcscmp(cls, L"MDIClient")) return TRUE;
  swprintf(want, 300, L"%ls -- ", g_source);
  HWND found = NULL;
  for (HWND c = GetWindow(h, GW_CHILD); c; c = GetWindow(c, GW_HWNDNEXT)) {
    if (!IsWindowVisible(c)) continue;
    GetWindowTextW(c, title, 512);
    if (!_wcsnicmp(title, want, wcslen(want))) found = c;
  }
  if (found) { w->child = found; w->frame = w->scanning; }
  return TRUE;
}

static BOOL CALLBACK ed_top(HWND h, LPARAM l) {
  EdWins *w = (EdWins *)l; DWORD pid;
  GetWindowThreadProcessId(h, &pid);
  if (!IsWindowVisible(h) || GetWindow(h, GW_OWNER) || !is_exe(pid, g_editor) || w->n_main >= 8) return TRUE;
  w->main[w->n_main++] = h;
  w->scanning = h;
  EnumChildWindows(h, ed_child, l);
  if (w->frame == h) w->frame_pid = pid;
  return TRUE;
}

/* The visible MDI children under a main window (its MDIClient need not be a direct child). */
static BOOL CALLBACK count_mdi(HWND h, LPARAM l) {
  wchar_t cls[64];
  GetClassNameW(h, cls, 64);
  if (!wcscmp(cls, L"MDIClient"))
    for (HWND c = GetWindow(h, GW_CHILD); c; c = GetWindow(c, GW_HWNDNEXT)) if (IsWindowVisible(c)) (*(int *)l)++;
  return TRUE;
}

static EdWins editor_windows(void) { EdWins w; ZeroMemory(&w, sizeof w); EnumWindows(ed_top, (LPARAM)&w); return w; }

/* The editor's main windows of a process this Compile() started (not among `before`) with nothing
   open in them, closed. S7kafapx compiling an .awl that compiles opens no window of the source and
   stays with its empty main window "LAD/STL/FBD : Program blocks" (VM, gpatch round 2): the GUI
   then sees the project busy. An editor running before, or one with a window open, stays. */
static void close_started(const Pids *before) {
  EdWins w = editor_windows();
  for (int i = 0; i < w.n_main; i++) {
    HWND frame = w.main[i]; DWORD pid; wchar_t title[256];
    GetWindowThreadProcessId(frame, &pid);
    if (has_pid(before, pid)) continue;
    int left = 0;
    EnumChildWindows(frame, count_mdi, (LPARAM)&left);
    GetWindowTextW(frame, title, 256);
    if (left) { say(L"%ls (pid %lu, \"%ls\") kept: %d window(s) open in it", g_editor_name, pid, title, left); continue; }
    PostMessageW(frame, WM_CLOSE, 0, 0);
    for (int j = 0; j < 50 && IsWindow(frame); j++) Sleep(100);
    int closed = !IsWindow(frame);
    say(closed ? L"%ls (pid %lu, \"%ls\") closed (Compile() started it)" : L"%ls (pid %lu, \"%ls\") still open after WM_CLOSE",
        g_editor_name, pid, title);
    if (closed) {
      HANDLE proc = OpenProcess(SYNCHRONIZE, FALSE, pid);
      if (proc) {
        DWORD waited = WaitForSingleObject(proc, 15000);
        CloseHandle(proc);
        if (waited != WAIT_OBJECT_0)
          say(L"%ls (pid %lu, \"%ls\") still running 15 s after its window closed", g_editor_name, pid, title);
      }
    }
  }
}

/* After the compile and the capture of its errors: closes the window of the source being written
   (that one, by its handle), then the editor this Compile() started when nothing else is open in
   it (`close_started`), also when the compile opened no window of the source. The user's own
   editor windows and an editor running before stay. The text in the window is the one compiled:
   no save question. */
static void close_leftover(const Pids *before) {
  EdWins w = editor_windows(); DWORD_PTR r;
  if (w.child) {
    SendMessageTimeoutW(w.child, WM_CLOSE, 0, 0, SMTO_ABORTIFHUNG, 5000, &r);
    for (int i = 0; i < 30 && IsWindow(w.child); i++) Sleep(100);
    say(IsWindow(w.child) ? L"%ls still open in the %ls after WM_CLOSE" : L"closed %ls in the %ls (Compile() leaves it open)",
        g_source, g_editor_name);
    if (IsWindow(w.child)) return;
  }
  close_started(before);
}

/* ---- tolerant compiler output / error pane reader (s7sclapx.exe, S7kafapx.exe) ----
   Confirmed on the VM (vmtest3): both s7sclapx.exe (.scl) and S7kafapx.exe (.awl) use an
   owner-drawn ListBox without LBS_HASSTRINGS (styles 0x50200111/0x50000111/0x50000121); item data
   points to an object whose +4 field holds the ANSI string pointer. Edit/RichEdit and ListView are
   also probed as fallbacks. */

typedef struct {
  wchar_t *buf;
  size_t n, cap;
  HWND frame;
  DWORD pid;
} OutputScan;

typedef struct {
  OutputScan *scan;
  HWND mdi;
  DWORD pid;
  int is_dialog;
} PaneCtx;

static void cap_append(OutputScan *s, const wchar_t *text) {
  if (!text || !text[0]) return;
  size_t len = wcslen(text);
  size_t need = s->n + len + 4;
  if (need > s->cap) {
    size_t nc = s->cap ? s->cap * 2 : 8192;
    while (nc < need) nc *= 2;
    s->buf = realloc(s->buf, nc * sizeof(wchar_t));
    s->cap = nc;
  }
  memcpy(s->buf + s->n, text, len * sizeof(wchar_t));
  s->n += len;
  if (s->n && s->buf[s->n - 1] != L'\n') {
    s->buf[s->n++] = L'\r';
    s->buf[s->n++] = L'\n';
  }
  s->buf[s->n] = 0;
}

static void lower_str(const wchar_t *in, wchar_t *out, size_t max) {
  size_t i = 0;
  for (; in[i] && i + 1 < max; i++) out[i] = towlower(in[i]);
  out[i] = 0;
}

static BOOL CALLBACK find_mdi_cb(HWND h, LPARAM l) {
  wchar_t cls[64];
  GetClassNameW(h, cls, 64);
  if (!_wcsicmp(cls, L"MDIClient")) { *(HWND *)l = h; return FALSE; }
  return TRUE;
}

static void read_text_ctrl(HWND h, OutputScan *s, const wchar_t *cls) {
  DWORD_PTR len = 0;
  if (!SendMessageTimeoutW(h, WM_GETTEXTLENGTH, 0, 0, SMTO_ABORTIFHUNG, 2000, &len) || len == 0) return;
  if (len > 262144) len = 262144;
  wchar_t *tmp = malloc((len + 1) * sizeof(wchar_t));
  if (!tmp) return;
  DWORD_PTR got = 0;
  if (SendMessageTimeoutW(h, WM_GETTEXT, (WPARAM)(len + 1), (LPARAM)tmp, SMTO_ABORTIFHUNG, 2000, &got)) {
    tmp[len] = 0;
    say(L"compile pane (%ls): %lu chars", cls, (unsigned long)wcslen(tmp));
    cap_append(s, tmp);
  }
  free(tmp);
}

/* An owner-drawn ListBox without LBS_HASSTRINGS (the SCL editor's error pane, style 0x50200111 on the
   VM, vmtest3) keeps no text: LB_GETTEXT gives the 4-byte item data. There the item data points to an
   object in s7sclapx whose second field (+4) points to the line as ANSI text ("Block: FC270",
   "E: L 01656 C 00028: Non-existent identifier."). Both are 32-bit processes. Read it from there. */
static int read_remote_ansi(HANDLE proc, DWORD addr, char *out, int cap) {
  SIZE_T n = 0;
  for (int want = cap - 1; want >= 16; want /= 2) {
    if (ReadProcessMemory(proc, (LPCVOID)(DWORD_PTR)addr, out, (SIZE_T)want, &n) && n > 0) {
      out[n] = 0;
      return 1;
    }
  }
  return 0;
}

static void read_ownerdrawn_listbox(HWND h, DWORD pid, DWORD_PTR cnt, OutputScan *s, const wchar_t *cls) {
  HANDLE proc = OpenProcess(PROCESS_VM_READ, FALSE, pid);
  if (!proc) { say(L"compile pane (%ls, owner-drawn): process not readable (%lu)", cls, GetLastError()); return; }
  int got = 0;
  for (DWORD_PTR i = 0; i < cnt; i++) {
    DWORD_PTR data = 0;
    if (!SendMessageTimeoutW(h, LB_GETITEMDATA, (WPARAM)i, 0, SMTO_ABORTIFHUNG, 2000, &data) || !data || data == (DWORD_PTR)LB_ERR) continue;
    DWORD text_ptr = 0; SIZE_T n = 0;
    if (!ReadProcessMemory(proc, (LPCVOID)(data + 4), &text_ptr, sizeof text_ptr, &n) || !text_ptr) continue;
    char a[1024];
    if (!read_remote_ansi(proc, text_ptr, a, (int)sizeof a)) continue;
    int printable = a[0] != 0;
    for (const unsigned char *c = (const unsigned char *)a; *c && printable; c++) if (*c < 0x20 && *c != '\t') printable = 0;
    if (!printable) continue;
    wchar_t w[1024];
    int wl = MultiByteToWideChar(CP_ACP, 0, a, -1, w, 1024);
    if (wl <= 0) continue;
    w[1023] = 0;
    cap_append(s, w);
    got++;
  }
  CloseHandle(proc);
  say(L"compile pane (%ls, owner-drawn): %d of %lu lines read through the item data", cls, got, (unsigned long)cnt);
}

static void read_listbox_ctrl(HWND h, DWORD pid, OutputScan *s, const wchar_t *cls) {
  DWORD_PTR cnt = 0;
  if (!SendMessageTimeoutW(h, LB_GETCOUNT, 0, 0, SMTO_ABORTIFHUNG, 2000, &cnt) || cnt == 0) return;
  if (cnt > 2000) cnt = 2000;
  LONG style = GetWindowLongW(h, GWL_STYLE);
  say(L"compile pane (%ls, style 0x%08lx): %lu items", cls, (unsigned long)style, (unsigned long)cnt);
  if ((style & (LBS_OWNERDRAWFIXED | LBS_OWNERDRAWVARIABLE)) && !(style & LBS_HASSTRINGS)) {
    read_ownerdrawn_listbox(h, pid, cnt, s, cls);
    return;
  }
  for (DWORD_PTR i = 0; i < cnt; i++) {
    DWORD_PTR len = 0;
    if (!SendMessageTimeoutW(h, LB_GETTEXTLEN, (WPARAM)i, 0, SMTO_ABORTIFHUNG, 2000, &len)) continue;
    if (len > 16384) len = 16384;
    wchar_t *tmp = malloc((len + 1) * sizeof(wchar_t));
    if (!tmp) continue;
    if (SendMessageTimeoutW(h, LB_GETTEXT, (WPARAM)i, (LPARAM)tmp, SMTO_ABORTIFHUNG, 2000, &len)) {
      tmp[len] = 0;
      cap_append(s, tmp);
    }
    free(tmp);
  }
}

static void read_listview_ctrl(HWND h, DWORD pid, OutputScan *s, const wchar_t *cls) {
  DWORD_PTR cnt = 0;
  if (!SendMessageTimeoutW(h, LVM_GETITEMCOUNT, 0, 0, SMTO_ABORTIFHUNG, 2000, &cnt) || cnt == 0) return;
  if (cnt > 500) cnt = 500;
  DWORD_PTR hdr_hwnd = 0, cols = 1;
  if (SendMessageTimeoutW(h, LVM_GETHEADER, 0, 0, SMTO_ABORTIFHUNG, 2000, &hdr_hwnd) && hdr_hwnd) {
    DWORD_PTR hc = 0;
    if (SendMessageTimeoutW((HWND)hdr_hwnd, HDM_GETITEMCOUNT, 0, 0, SMTO_ABORTIFHUNG, 2000, &hc) && hc > 0) cols = hc;
  } else {
    cols = 6; /* probe up to 6 columns if no header */
  }
  if (cols > 12) cols = 12;
  HANDLE proc = OpenProcess(PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE, FALSE, pid);
  if (!proc) return;
  void *rbuf = VirtualAllocEx(proc, NULL, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
  if (!rbuf) { CloseHandle(proc); return; }
  say(L"compile pane (%ls): %lu rows x %lu cols", cls, (unsigned long)cnt, (unsigned long)cols);
  for (DWORD_PTR r = 0; r < cnt; r++) {
    wchar_t row[2048]; row[0] = 0;
    for (DWORD_PTR c = 0; c < cols; c++) {
      LVITEMW lvi; ZeroMemory(&lvi, sizeof lvi);
      lvi.iItem = (int)r;
      lvi.iSubItem = (int)c;
      lvi.pszText = (LPWSTR)((BYTE *)rbuf + 256);
      lvi.cchTextMax = 512;
      SIZE_T n = 0;
      if (!WriteProcessMemory(proc, rbuf, &lvi, sizeof lvi, &n)) continue;
      DWORD_PTR got = 0;
      if (!SendMessageTimeoutW(h, LVM_GETITEMTEXTW, (WPARAM)r, (LPARAM)rbuf, SMTO_ABORTIFHUNG, 2000, &got)) continue;
      wchar_t cell[512]; ZeroMemory(cell, sizeof cell);
      if (ReadProcessMemory(proc, (BYTE *)rbuf + 256, cell, sizeof(cell) - sizeof(wchar_t), &n) && cell[0]) {
        if (row[0]) wcsncat(row, L"\t", 2047 - wcslen(row));
        wcsncat(row, cell, 2047 - wcslen(row));
      }
    }
    if (row[0]) cap_append(s, row);
  }
  VirtualFreeEx(proc, rbuf, 0, MEM_RELEASE);
  CloseHandle(proc);
}

static BOOL CALLBACK pane_child_cb(HWND h, LPARAM l) {
  PaneCtx *ctx = (PaneCtx *)l;
  if (ctx->mdi && (h == ctx->mdi || IsChild(ctx->mdi, h))) return TRUE;
  wchar_t cls[128], lcls[128];
  GetClassNameW(h, cls, 128);
  lower_str(cls, lcls, 128);
  if (!wcscmp(lcls, L"toolbarwindow32") || !wcscmp(lcls, L"msctls_statusbar32") ||
      !wcscmp(lcls, L"combobox") || !wcscmp(lcls, L"button") ||
      !wcscmp(lcls, L"scrollbar") || !wcscmp(lcls, L"systabcontrol32") ||
      !wcscmp(lcls, L"mdiclient")) {
    return TRUE;
  }
  if (wcsstr(lcls, L"edit")) read_text_ctrl(h, ctx->scan, cls);
  else if (!wcscmp(lcls, L"listbox")) read_listbox_ctrl(h, ctx->pid, ctx->scan, cls);
  else if (wcsstr(lcls, L"listview")) read_listview_ctrl(h, ctx->pid, ctx->scan, cls);
  else if (ctx->is_dialog && !wcscmp(lcls, L"static")) read_text_ctrl(h, ctx->scan, cls);
  return TRUE;
}

static BOOL CALLBACK pane_top_cb(HWND h, LPARAM l) {
  OutputScan *s = (OutputScan *)l;
  if (!IsWindowVisible(h)) return TRUE;
  DWORD pid = 0;
  GetWindowThreadProcessId(h, &pid);
  wchar_t cls[64];
  GetClassNameW(h, cls, 64);
  /* the window holding the source, or a dialog of its process (a compile message box) */
  if (h != s->frame && (pid != s->pid || wcscmp(cls, L"#32770"))) return TRUE;
  HWND mdi = NULL;
  EnumChildWindows(h, find_mdi_cb, (LPARAM)&mdi);
  PaneCtx ctx = { s, mdi, pid, !wcscmp(cls, L"#32770") };
  EnumChildWindows(h, pane_child_cb, (LPARAM)&ctx);
  return TRUE;
}

/* The error pane belongs to the editor's main window, not to the MDI window of a source (VM, dconf:
   after a failed s7sync_FC1 the pane kept "Keyword STANDARD not permitted", and the next block, which
   compiled without opening a window, was reported with that error). So the pane is read only from
   the main window that holds the source being written; none holds it: nothing is read. */
static void capture_compile_output(void) {
  OutputScan s; ZeroMemory(&s, sizeof s);
  EdWins w = editor_windows();
  if (!w.child) { say(L"no %ls window of %ls: no compile output read", g_editor_name, g_source); return; }
  s.frame = w.frame; s.pid = w.frame_pid;
  EnumWindows(pane_top_cb, (LPARAM)&s);
  if (s.buf && s.n > 0) {
    wchar_t path[MAX_PATH]; swprintf(path, MAX_PATH, L"%ls\\compile-output.txt", g_out);
    HANDLE h = CreateFileW(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    if (h != INVALID_HANDLE_VALUE) { put_utf8(h, s.buf); CloseHandle(h); }
  }
  free(s.buf);
}

static double since(DWORD t) { return (GetTickCount() - t) / 1000.0; }

/* ---- symbol import ---- */

typedef struct { const Pids *before; int closed; } CloseCtx;

/* A top window of a Notepad that was not running before the import: STEP 7 opened it on its log.
   The file is unchanged, so WM_CLOSE asks nothing. */
static BOOL CALLBACK close_new_notepad(HWND h, LPARAM l) {
  CloseCtx *c = (CloseCtx *)l; DWORD pid;
  GetWindowThreadProcessId(h, &pid);
  if (!IsWindowVisible(h) || GetWindow(h, GW_OWNER) || has_pid(c->before, pid) || !is_exe(pid, L"notepad.exe")) return TRUE;
  PostMessageW(h, WM_CLOSE, 0, 0);
  c->closed++;
  return TRUE;
}

/* S7Tmp\sym_imp.txt beside the COM server: the server's InprocServer32 path, and each folder above it. */
static int find_import_log(wchar_t *out) {
  CLSID cls; wchar_t *s = NULL, key[128], dll[MAX_PATH]; DWORD sz = sizeof dll;
  if (FAILED(CLSIDFromProgID(L"Simatic.Simatic", &cls)) || FAILED(StringFromCLSID(&cls, &s))) return 0;
  swprintf(key, 128, L"CLSID\\%ls\\InprocServer32", s);
  CoTaskMemFree(s);
  if (RegGetValueW(HKEY_CLASSES_ROOT, key, NULL, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, NULL, dll, &sz) != ERROR_SUCCESS) return 0;
  for (wchar_t *cut = wcsrchr(dll, L'\\'); cut; cut = wcsrchr(dll, L'\\')) {
    *cut = 0;
    swprintf(out, MAX_PATH, L"%ls\\S7Tmp\\sym_imp.txt", dll);
    if (GetFileAttributesW(out) != INVALID_FILE_ATTRIBUTES) return 1;
  }
  return 0;
}

/* The import log (ANSI) into OUTDIR\sym_imp.txt (UTF-8) and its counts line into `summary`. */
static void copy_import_log(const wchar_t *log, FILETIME since_ft, wchar_t *summary, int len) {
  summary[0] = 0;
  WIN32_FILE_ATTRIBUTE_DATA a;
  if (!GetFileAttributesExW(log, GetFileExInfoStandard, &a) || CompareFileTime(&a.ftLastWriteTime, &since_ft) < 0) {
    swprintf(summary, len, L"STEP 7 wrote no import log");
    return;
  }
  HANDLE h = CreateFileW(log, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
  if (h == INVALID_HANDLE_VALUE) { swprintf(summary, len, L"import log not readable: %lu", GetLastError()); return; }
  char buf[65536]; DWORD got = 0;
  ReadFile(h, buf, sizeof buf - 1, &got, NULL); CloseHandle(h); buf[got] = 0;
  int n = MultiByteToWideChar(CP_ACP, 0, buf, -1, NULL, 0);
  wchar_t *w = malloc((n > 0 ? n : 1) * sizeof *w); w[0] = 0;
  if (n > 0) MultiByteToWideChar(CP_ACP, 0, buf, -1, w, n);
  wchar_t path[MAX_PATH]; swprintf(path, MAX_PATH, L"%ls\\sym_imp.txt", g_out);
  HANDLE o = CreateFileW(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
  if (o != INVALID_HANDLE_VALUE) { put_utf8(o, w); CloseHandle(o); }
  /* "Error: 0, Warning(s): 0, Conflict(s): 0" */
  wchar_t *e = wcsstr(w, L"Error");
  if (e) {
    int k = 0;
    while (e[k] && e[k] != L'\r' && e[k] != L'\n' && k < len - 1) { summary[k] = e[k]; k++; }
    summary[k] = 0;
  }
  free(w);
}

/* SymbolTable.Import(file, mode) into the program `pr`; ends the helper. */
static void import_symbols(IDispatch *pr, const wchar_t *file, const wchar_t *mode) {
  long flag = wcstol(mode, NULL, 10);
  if (flag != 1 && flag != 2) finish(0, L"symbol import mode %ls: only 1 (name leading) or 2 (address leading)", mode);
  if (GetFileAttributesW(file) == INVALID_FILE_ATTRIBUTES) finish(0, L"%ls: no such file", file);
  IDispatch *table = obj(pr, L"SymbolTable");
  if (!table) finish(0, L"the program has no symbol table: %ls", g_err);
  wchar_t log[MAX_PATH]; int has_log = find_import_log(log);
  FILETIME now; GetSystemTimeAsFileTime(&now);
  Pids before = procs(L"notepad.exe");
  DWORD t = GetTickCount();
  VARIANT a[2], r;
  a[1].vt = VT_BSTR; a[1].bstrVal = SysAllocString(file);
  a[0].vt = VT_I4; a[0].lVal = flag;
  HRESULT hr = call(table, L"Import", DISPATCH_METHOD, a, 2, &r);
  SysFreeString(a[1].bstrVal);
  wchar_t err[1024]; wcscpy(err, g_err);
  long ret = SUCCEEDED(hr) && SUCCEEDED(VariantChangeType(&r, &r, 0, VT_I4)) ? r.lVal : -1;
  say(L"Import(%ls, %ld): %ls, returned %ld (%.1fs)", file, flag, SUCCEEDED(hr) ? L"done" : err, ret, since(t));
  /* STEP 7 opens its log in Notepad after an import: wait up to 5 s for it, close it */
  CloseCtx c = { &before, 0 };
  for (int i = 0; i < 50 && !c.closed; i++) { Sleep(100); EnumWindows(close_new_notepad, (LPARAM)&c); }
  say(c.closed ? L"closed the Notepad STEP 7 opened on its import log" : L"no Notepad opened on the import log");
  wchar_t summary[512] = L"import log not found";
  if (has_log) copy_import_log(log, now, summary, 512);
  if (FAILED(hr)) finish(0, L"symbols not imported: %ls (%ls)", err, summary);
  finish(1, L"symbols imported (mode %ld, returned %ld): %ls", flag, ret, summary);
}

/* Case-insensitive substring search for the COM error texts. */
static int contains_ci(const wchar_t *s, const wchar_t *needle) {
  for (; *s; s++) {
    const wchar_t *a = s, *b = needle;
    while (*b && towlower((wint_t)*a) == towlower((wint_t)*b)) { a++; b++; }
    if (!*b) return 1;
  }
  return 0;
}

static int parse_u32(const char *b, int len, unsigned *out) {
  while (len && (*b == ' ' || *b == '\t')) { b++; len--; }
  while (len && (b[len - 1] == ' ' || b[len - 1] == '\t')) len--;
  if (!len) return 0;
  unsigned v = 0;
  for (int i = 0; i < len; i++) {
    if (b[i] < '0' || b[i] > '9') return 0;
    v = v * 10 + (unsigned)(b[i] - '0');
  }
  *out = v;
  return 1;
}

/* Read-only diagnosis of a project's Global\Language when Projects.Add rejects its name: a
   project whose language entries are none STEP 7 has needs a language entry STEP 7 has
   installed (the file is not changed). */
static void language_diagnosis(const wchar_t *project, wchar_t *out, int len) {
  const wchar_t *need = L"the project needs a language entry STEP 7 has installed (the file was not changed)";
  wchar_t path[MAX_PATH];
  swprintf(path, MAX_PATH, L"%ls\\Global\\Language", project);
  HANDLE h = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                         NULL, OPEN_EXISTING, 0, NULL);
  if (h == INVALID_HANDLE_VALUE) {
    swprintf(out, len, L"Global\\Language could not be read (error %lu); %ls", GetLastError(), need);
    return;
  }
  char buf[65536]; DWORD n = 0;
  ReadFile(h, buf, sizeof buf, &n, NULL);
  CloseHandle(h);
  wchar_t list[4096] = L"";
  int pos = 0, found = 0;
  while (pos < (int)n) {
    int start[6], end[6], ok = 1;
    for (int k = 0; k < 6; k++) {
      start[k] = pos;
      while (pos < (int)n && buf[pos] != '\n') pos++;
      end[k] = pos;
      if (end[k] > start[k] && buf[end[k] - 1] == '\r') end[k]--;
      if (pos < (int)n) pos++;
    }
    unsigned id = 0, ansi = 0;
    if (!parse_u32(buf + start[1], end[1] - start[1], &id) ||
        !parse_u32(buf + start[3], end[3] - start[3], &ansi)) ok = 0;
    if (!ok) break;
    wchar_t name[256]; name[0] = 0;
    int nl = end[5] - start[5];
    if (nl > 0 && ansi >= 437 && ansi <= 65001) {
      int k = MultiByteToWideChar(ansi, 0, buf + start[5], nl, name, 255);
      if (k > 0) name[k] = 0;
    }
    if (!name[0]) {
      int k = 0;
      for (int i = 0; i < nl && k < 255; i++) name[k++] = (unsigned char)buf[start[5] + i];
      name[k] = 0;
    }
    wchar_t entry[512];
    swprintf(entry, 512, L"%u (%ls)", id, name);
    if (found && wcslen(list) + 2 < 4095) wcscat(list, L", ");
    if (wcslen(list) + wcslen(entry) < 4095) wcsncat(list, entry, 4095 - wcslen(list));
    found++;
  }
  if (found) swprintf(out, len, L"Global\\Language languages found: %ls; %ls", list, need);
  else swprintf(out, len, L"Global\\Language has no languages; %ls", need);
}

static void project_add_error(const wchar_t *project, const wchar_t *err, wchar_t *out, int len) {
  if (!contains_ci(err, L"the name you want for the project or the library is not valid")) {
    wcsncpy(out, err, (size_t)len - 1); out[len - 1] = 0;
    return;
  }
  wchar_t diag[4096];
  language_diagnosis(project, diag, 4096);
  swprintf(out, len, L"%ls; %ls", err, diag);
}

static void copy_block(IDispatch *s7, IDispatch *pr, const wchar_t *pname, const wchar_t *from, const wchar_t *name);

int wmain(int argc, wchar_t **argv) {
  if (argc < 8) { fwprintf(stderr, L"usage: s7write32 PROJECTDIR OUTDIR PROGRAM PARENT BLOCK FILE SOURCENAME [nocheck]\n"); return 2; }
  const wchar_t *project = argv[1], *pname = argv[3], *pparent = argv[4], *block = argv[5], *file = argv[6];
  prepare_out(argv[2]);
  wchar_t old_out[MAX_PATH]; swprintf(old_out, MAX_PATH, L"%ls\\compile-output.txt", g_out);
  DeleteFileW(old_out);
  check_bits();
  wcsncpy(g_source, argv[7], 255);
  int is_source = !wcscmp(block, L"SOURCE");
  if (!ends_with_ci(file, L".scl")) { g_editor = L"S7kafapx.exe"; g_editor_name = L"LAD/STL/FBD editor"; }
  int is_symbols = !wcscmp(block, L"SYMBOLS");
  int is_copy = !wcscmp(block, L"COPY");
  int is_remove = !wcscmp(block, L"REMOVE");
  if (block[0] && !is_source && !is_symbols && !is_copy && !is_remove && wcsncmp(g_source, L"s7sync_", 7))
    finish(0, L"the source name %ls is not s7daemon's (s7sync_...)", g_source);
  wchar_t osv[32];
  say(L"write %ls %ls|%ls %ls from %ls (helper sees Windows %ls)", project, pname, pparent, block, file, seen_os(osv, 32));

  IDispatch *s7 = create_simatic();
  List hits = find_project(s7, project);
  if (hits.n > 1) finish(0, L"STEP 7 lists %ls %d times", project, hits.n);
  IDispatch *proj;
  if (hits.n == 0) {
    wchar_t pat[MAX_PATH], s7p[MAX_PATH]; WIN32_FIND_DATAW fd;
    swprintf(pat, MAX_PATH, L"%ls\\*.s7p", project);
    HANDLE f = FindFirstFileW(pat, &fd);
    if (f == INVALID_HANDLE_VALUE) finish(0, L"no .s7p in %ls", project);
    FindClose(f);
    swprintf(s7p, MAX_PATH, L"%ls\\%ls", project, fd.cFileName);
    VARIANT a[1], r; a[0].vt = VT_BSTR; a[0].bstrVal = SysAllocString(s7p);
    IDispatch *list = obj(s7, L"Projects");
    if (FAILED(call(list, L"Add", DISPATCH_METHOD, a, 1, &r)) || r.vt != VT_DISPATCH) {
      wchar_t why[4096];
      project_add_error(project, g_err, why, 4096);
      finish(0, L"%ls not added to STEP 7's project list: %ls", s7p, why);
    }
    proj = r.pdispVal;
    say(L"registered %ls in STEP 7's project list (it was missing)", s7p);
  } else proj = hits.at[0];
  if (!block[0]) finish(1, L"%ls is in STEP 7's project list", project);

  /* the program: by name, and by its parent (the CPU) when both are known */
  List progs = items(obj(proj, L"Programs")); IDispatch *pr = NULL; int n = 0; wchar_t projname[256];
  str(proj, L"Name", projname, 256);
  for (int i = 0; i < progs.n; i++) {
    wchar_t nm[256], par[256];
    str(progs.at[i], L"Name", nm, 256); parent_name(progs.at[i], projname, par, 256);
    if (!wcscmp(nm, pname) && (!pparent[0] || !par[0] || !wcscmp(par, pparent))) { pr = progs.at[i]; n++; }
  }
  if (n == 0) finish(0, L"the project has no S7 program %ls under %ls", pname, pparent);
  if (n > 1) finish(0, L"the project has %d S7 programs named %ls under %ls", n, pname, pparent);
  if (!wcscmp(block, L"SYMBOLS")) import_symbols(pr, file, argv[7]);
  if (is_copy) copy_block(s7, pr, pname, file, argv[7]);
  IDispatch *src = folder(pr, SOURCES_TYPE, L"Sources", L"Sources Files", L"Quellen");
  if (!src) finish(0, L"program %ls has no Sources folder", pname);
  /* REMOVE: a new source a patch failed to compile, gone again (its block was never written) */
  if (is_remove) {
    if (!drop_own(src)) finish(0, L"%ls: source not removed (is it open in an editor?): %ls", g_source, g_err);
    finish(1, L"%ls removed", g_source);
  }

  /* for a single block: open in an editor? Its source then fails at once */
  /* `nocheck`: a stub from the build's declarations of a block STEP 7 gives no source of */
  int precheck = argc < 9 || wcscmp(argv[8], L"nocheck");
  if (!is_source && precheck) {
    IDispatch *blocks = folder(pr, BLOCKS_TYPE, L"Blocks", NULL, L"Bausteine");
    if (blocks) {
      List bl = items(obj(blocks, L"Next")); IDispatch *x = NULL; wchar_t nm[64];
      for (int i = 0; i < bl.n && !x; i++) if (!wcscmp(str(bl.at[i], L"Name", nm, 64), block)) x = bl.at[i];
      if (x) {
        wchar_t probe[MAX_PATH]; swprintf(probe, MAX_PATH, L"%ls\\precheck-%ls.awl", g_out, block);
        DWORD t = GetTickCount();
        if (FAILED(generate(x, probe))) {
          say(L"precheck: %ls (%.1fs); once more after 5 s", g_err, since(t));
          Sleep(5000);
          if (FAILED(generate(x, probe)))
            finish(0, L"%ls not written: STEP 7 gives no source of it (%ls): is it open in an editor?", block, g_err);
        }
        say(L"precheck: %ls gives its source (%.1fs)", block, since(t));
        DeleteFileW(probe);
      } else say(L"precheck: %ls is new", block);
    }
  }

  if (!drop_own(src) && is_source)
    finish(0, L"%ls: existing source could not be removed (is it open in an editor?): %ls", g_source, g_err);

  DWORD t = GetTickCount();
  VARIANT a[3], r;
  a[2].vt = VT_BSTR; a[2].bstrVal = SysAllocString(g_source);
  a[1].vt = VT_I4; a[1].lVal = 65;
  a[0].vt = VT_BSTR; a[0].bstrVal = SysAllocString(file);
  IDispatch *srcs = obj(src, L"Next");
  if (FAILED(call(srcs, L"Add", DISPATCH_METHOD, a, 3, &r)) || r.vt != VT_DISPATCH) finish(0, L"%ls: source not added: %ls", is_source ? g_source : block, g_err);
  say(L"added source %ls (%.1fs)", g_source, since(t));
  t = GetTickCount();
  Pids editors = procs(g_editor);
  wchar_t st[1100] = L"compiled";
  if (FAILED(call(r.pdispVal, L"Compile", DISPATCH_METHOD, NULL, 0, NULL))) swprintf(st, 1100, L"compile error: %ls", g_err);
  say(L"%ls (%.1fs)", st, since(t));
  IDispatch_Release(r.pdispVal);
  capture_compile_output();
  /* the source's window closed after its errors are read: the rollback, the removal of a block's
     temporary source and the next write are not blocked by it, and its pane is read by no later write */
  close_leftover(&editors);
  if (!is_source) {
    if (!drop_own(src))
      finish(0, L"%ls: STEP 7 kept the source %ls open after the compile (is the block open in an editor? see the editor's "
                L"error list; close its windows, the source goes at the next write)", block, g_source);
  }
  if (wcscmp(st, L"compiled")) finish(0, L"%ls %ls", is_source ? g_source : block, st);
  finish(1, L"%ls compiled (to be verified)", is_source ? g_source : block);
  return 0;
}

/* The blocks folder of `pr`; ends the helper when it has none. */
static IDispatch *blocks_of(IDispatch *pr, const wchar_t *what) {
  IDispatch *b = folder(pr, BLOCKS_TYPE, L"Blocks", NULL, L"Bausteine");
  if (!b) finish(0, L"%ls has no Blocks folder", what);
  return b;
}

/* The block `name` in the Blocks folder `blocks`, or NULL. */
static IDispatch *block_in(IDispatch *blocks, const wchar_t *name) {
  List bl = items(obj(blocks, L"Next")); wchar_t nm[64];
  for (int i = 0; i < bl.n; i++) if (!wcscmp(str(bl.at[i], L"Name", nm, 64), name)) return bl.at[i];
  return NULL;
}

/* A block COPY takes: an S7 block, or a system block (SFB/SFC) from the Standard Library or an
   original; is_block leaves them out, as the reader lists no system block. */
static int is_copied_block(const wchar_t *n) {
  if ((!wcsncmp(n, L"SFB", 3) || !wcsncmp(n, L"SFC", 3)) && n[3]) {
    const wchar_t *p = n + 3;
    while (*p >= L'0' && *p <= L'9') p++;
    return !*p;
  }
  return is_block(n);
}

/* COPY: `name` from the program `pname` of the project at `from` ("" = the Standard Library)
   into `pr`; ends the helper. The other project is only read. */
static void copy_block(IDispatch *s7, IDispatch *pr, const wchar_t *pname, const wchar_t *from, const wchar_t *name) {
  if (!is_copied_block(name)) finish(0, L"%ls is no block name", name);
  IDispatch *dest = blocks_of(pr, pname), *x = NULL;
  wchar_t whence[MAX_PATH + 32];
  if (from[0]) {
    List found = find_project(s7, from);
    if (found.n == 0) finish(0, L"%ls is not in STEP 7's project list: open it once in SIMATIC Manager", from);
    List progs = items(obj(found.at[0], L"Programs")); wchar_t nm[256];
    for (int i = 0; i < progs.n && !x; i++)
      if (!wcscmp(str(progs.at[i], L"Name", nm, 256), pname)) x = block_in(blocks_of(progs.at[i], from), name);
    swprintf(whence, MAX_PATH + 32, L"%ls", from);
  } else {
    List all = items(obj(s7, L"Projects")); wchar_t path[MAX_PATH];
    for (int i = 0; i < all.n && !x; i++) {
      str(all.at[i], L"LogPath", path, MAX_PATH); trim_path(path);
      if (!ends_with_ci(path, L"\\S7libs\\stdlib30")) continue;
      List progs = items(obj(all.at[i], L"Programs"));
      for (int j = 0; j < progs.n && !x; j++) {
        IDispatch *b = folder(progs.at[j], BLOCKS_TYPE, L"Blocks", NULL, L"Bausteine");
        if (b) x = block_in(b, name);
      }
    }
    wcscpy(whence, L"the Standard Library");
  }
  if (!x) finish(0, L"%ls is not in %ls", name, whence);
  /* the block of that name goes first (g_source is the block's name in this mode) */
  IDispatch *old = block_in(dest, name);
  if (old && !drop_own(dest))
    finish(0, L"%ls not removed before the copy (open in an editor?): %ls", name, g_err);
  VARIANT a[1]; a[0].vt = VT_DISPATCH; a[0].pdispVal = dest;
  DWORD t = GetTickCount();
  if (FAILED(call(x, L"Copy", DISPATCH_METHOD, a, 1, NULL)))
    finish(0, L"%ls not copied from %ls%ls: %ls", name, whence, old ? L" (the project's own was removed)" : L"", g_err);
  say(L"copied %ls from %ls (%.1fs)", name, whence, since(t));
  finish(1, L"%ls copied from %ls", name, whence);
}
