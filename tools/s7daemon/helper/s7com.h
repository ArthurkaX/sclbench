/* s7daemon's COM helpers, the part both share: Simatic.Simatic through IDispatch, from a 32-bit
   exe WITHOUT a manifest. Such a process sees Windows 6.2, as STEP 7's own programs do, and STEP 7
   then posts its change notes to Step7\S7DATA\, which SIMATIC Manager watches: the Manager shows a
   change at once and keeps its selection (com-probe-1210.md E6). From 32-bit powershell.exe (a
   Windows 10 manifest) the same calls go to Step7\NotiFile.dat and the Manager shows nothing
   until F5.
   Only property reads and the calls named in s7read.c / s7write.c: no member is called by a name
   that comes from outside. Never here: UnattendedServerMode (the helper shares the user's editor
   process), the removal of a project (it deletes the project from disk).
   Output: UTF-8 lines on stdout, the last one "OK <text>" or "FAIL <text>"; a log in <out>\s7daemon.log. */
#define COBJMACROS
#include <windows.h>
#include <oleauto.h>
#include <stdio.h>
#include <stdlib.h>
#include <wchar.h>

#define BLOCKS_TYPE 1138689
#define SOURCES_TYPE 1122308
#define SOURCE_AWL 1122309
#define SOURCE_SCL 1122310
#define SOURCE_AWL_ENC 1139210
#define SOURCE_SCL_ENC 1139211

static wchar_t g_out[MAX_PATH];
static wchar_t g_err[1024]; /* the last COM error, as text */

static void put_utf8(HANDLE h, const wchar_t *s) {
  int n = WideCharToMultiByte(CP_UTF8, 0, s, -1, NULL, 0, NULL, NULL);
  if (n <= 1) return;
  char *b = malloc(n);
  WideCharToMultiByte(CP_UTF8, 0, s, -1, b, n, NULL, NULL);
  DWORD w; WriteFile(h, b, (DWORD)(n - 1), &w, NULL);
  free(b);
}

static void say(const wchar_t *fmt, ...) {
  wchar_t line[4096]; SYSTEMTIME t; GetLocalTime(&t);
  int k = swprintf(line, 4096, L"%02d:%02d:%02d ", t.wHour, t.wMinute, t.wSecond);
  va_list a; va_start(a, fmt); vswprintf(line + k, 4096 - k, fmt, a); va_end(a);
  wcscat(line, L"\r\n");
  wchar_t path[MAX_PATH]; swprintf(path, MAX_PATH, L"%ls\\s7daemon.log", g_out);
  HANDLE h = CreateFileW(path, FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_ALWAYS, 0, NULL);
  if (h != INVALID_HANDLE_VALUE) { put_utf8(h, line); CloseHandle(h); }
}

static void finish(int ok, const wchar_t *fmt, ...) {
  wchar_t text[4096]; int k = swprintf(text, 4096, ok ? L"OK " : L"FAIL ");
  va_list a; va_start(a, fmt); vswprintf(text + k, 4096 - k, fmt, a); va_end(a);
  for (wchar_t *p = text; *p; p++) if (*p == L'\r' || *p == L'\n') *p = L' ';
  say(L"%ls", text);
  wcscat(text, L"\r\n");
  put_utf8(GetStdHandle(STD_OUTPUT_HANDLE), text);
  ExitProcess(ok ? 0 : 1);
}

/* One IDispatch call; on failure g_err says why. args in reverse order, as IDispatch wants them. */
static HRESULT call(IDispatch *d, const wchar_t *name, WORD flags, VARIANT *args, int n, VARIANT *out) {
  DISPID id; LPOLESTR nm = (LPOLESTR)name; VARIANT dummy;
  if (!out) out = &dummy;
  VariantInit(out);
  g_err[0] = 0;
  if (!d) { swprintf(g_err, 1024, L"%ls on nothing", name); return E_POINTER; }
  HRESULT hr = IDispatch_GetIDsOfNames(d, &IID_NULL, &nm, 1, LOCALE_USER_DEFAULT, &id);
  if (FAILED(hr)) { swprintf(g_err, 1024, L"no member %ls (0x%08lx)", name, (unsigned long)hr); return hr; }
  DISPPARAMS p = { args, NULL, (UINT)n, 0 }; EXCEPINFO ex; UINT bad = 0;
  memset(&ex, 0, sizeof ex);
  hr = IDispatch_Invoke(d, id, &IID_NULL, LOCALE_USER_DEFAULT, flags, &p, out, &ex, &bad);
  if (hr == DISP_E_EXCEPTION && ex.pfnDeferredFillIn) ex.pfnDeferredFillIn(&ex);
  if (FAILED(hr)) {
    HRESULT code = (hr == DISP_E_EXCEPTION && FAILED(ex.scode)) ? ex.scode : hr;
    swprintf(g_err, 1024, L"%ls failed: 0x%08lx%ls%ls", name, (unsigned long)code,
             ex.bstrDescription ? L" " : (code == E_FAIL ? L" (E_FAIL)" : L""), ex.bstrDescription ? ex.bstrDescription : L"");
    for (wchar_t *q = g_err; *q; q++) if (*q == L'\t' || *q == L'\r' || *q == L'\n') *q = L' ';
  }
  if (ex.bstrDescription) SysFreeString(ex.bstrDescription);
  if (ex.bstrSource) SysFreeString(ex.bstrSource);
  if (ex.bstrHelpFile) SysFreeString(ex.bstrHelpFile);
  if (out == &dummy) VariantClear(&dummy);
  return hr;
}

static IDispatch *obj(IDispatch *d, const wchar_t *name) {
  VARIANT v;
  if (FAILED(call(d, name, DISPATCH_PROPERTYGET | DISPATCH_METHOD, NULL, 0, &v))) return NULL;
  if (v.vt == VT_DISPATCH) return v.pdispVal;
  VariantClear(&v);
  return NULL;
}

/* A string property into buf; "" when it fails. */
static wchar_t *str(IDispatch *d, const wchar_t *name, wchar_t *buf, int len) {
  VARIANT v; buf[0] = 0;
  if (FAILED(call(d, name, DISPATCH_PROPERTYGET, NULL, 0, &v))) return buf;
  if (v.vt != VT_BSTR) VariantChangeType(&v, &v, 0, VT_BSTR);
  if (v.vt == VT_BSTR && v.bstrVal) { wcsncpy(buf, v.bstrVal, len - 1); buf[len - 1] = 0; }
  VariantClear(&v);
  return buf;
}

static long num(IDispatch *d, const wchar_t *name) {
  VARIANT v;
  if (FAILED(call(d, name, DISPATCH_PROPERTYGET, NULL, 0, &v))) return -1;
  if (FAILED(VariantChangeType(&v, &v, 0, VT_I4))) { VariantClear(&v); return -1; }
  return v.lVal;
}

/* OLE DATE property formatted as exact 64-bit hex bits for change comparison. */
static wchar_t *date_bits(IDispatch *d, const wchar_t *name, wchar_t *buf, int len) {
  VARIANT v; buf[0] = 0;
  if (FAILED(call(d, name, DISPATCH_PROPERTYGET, NULL, 0, &v))) return buf;
  if (v.vt != VT_DATE && FAILED(VariantChangeType(&v, &v, 0, VT_DATE))) { VariantClear(&v); return buf; }
  unsigned long long bits = 0;
  memcpy(&bits, &v.date, sizeof(double));
  swprintf(buf, len, L"%016llx", bits);
  VariantClear(&v);
  return buf;
}

typedef struct { IDispatch **at; int n, cap; } List;

/* The members of a collection, through _NewEnum. */
static List items(IDispatch *coll) {
  List l = { NULL, 0, 0 };
  if (!coll) return l;
  VARIANT v; DISPPARAMS p = { NULL, NULL, 0, 0 }; VariantInit(&v);
  if (FAILED(IDispatch_Invoke(coll, DISPID_NEWENUM, &IID_NULL, LOCALE_USER_DEFAULT, DISPATCH_PROPERTYGET | DISPATCH_METHOD, &p, &v, NULL, NULL))) return l;
  IEnumVARIANT *e = NULL;
  IUnknown *u = v.vt == VT_DISPATCH ? (IUnknown *)v.pdispVal : v.vt == VT_UNKNOWN ? v.punkVal : NULL;
  if (!u || FAILED(IUnknown_QueryInterface(u, &IID_IEnumVARIANT, (void **)&e))) { VariantClear(&v); return l; }
  VARIANT it; ULONG got;
  VariantInit(&it);
  while (IEnumVARIANT_Next(e, 1, &it, &got) == S_OK && got == 1) {
    if (it.vt == VT_DISPATCH && it.pdispVal) {
      if (l.n == l.cap) { l.cap = l.cap ? l.cap * 2 : 64; l.at = realloc(l.at, l.cap * sizeof *l.at); }
      l.at[l.n++] = it.pdispVal;
    } else VariantClear(&it);
    VariantInit(&it);
  }
  IEnumVARIANT_Release(e);
  VariantClear(&v);
  return l;
}

static void trim_path(wchar_t *s) { size_t n = wcslen(s); while (n && (s[n - 1] == L'\\' || s[n - 1] == L' ')) s[--n] = 0; }

/* The name of a program's parent ("" when it has none, it fails, or it is the project itself: on
   the VM an S7 program's Parent was the project "orc", not its CPU). */
static wchar_t *parent_name(IDispatch *o, const wchar_t *project, wchar_t *buf, int len) {
  buf[0] = 0;
  IDispatch *p = obj(o, L"Parent");
  if (p) { str(p, L"Name", buf, len); IDispatch_Release(p); }
  if (!wcscmp(buf, project)) buf[0] = 0;
  return buf;
}

/* A folder of a program by its COM type, else by its English or German name (as ops::import_build). */
static IDispatch *folder(IDispatch *prog, long type, const wchar_t *en, const wchar_t *en2, const wchar_t *de) {
  List l = items(obj(prog, L"Next")); wchar_t nm[256];
  for (int i = 0; i < l.n; i++) if (num(l.at[i], L"ConcreteType") == type) return l.at[i];
  for (int i = 0; i < l.n; i++) {
    str(l.at[i], L"Name", nm, 256);
    if (!wcscmp(nm, en) || (en2 && !wcscmp(nm, en2)) || !wcscmp(nm, de)) return l.at[i];
  }
  return NULL;
}

/* The projects STEP 7 lists for this Windows user whose folder is `want` (names repeat). */
static List find_project(IDispatch *s7, const wchar_t *want_in) {
  wchar_t want[MAX_PATH], path[MAX_PATH]; List hits = { NULL, 0, 0 };
  wcsncpy(want, want_in, MAX_PATH - 1); want[MAX_PATH - 1] = 0; trim_path(want);
  List all = items(obj(s7, L"Projects"));
  for (int i = 0; i < all.n; i++) {
    str(all.at[i], L"LogPath", path, MAX_PATH); trim_path(path);
    if (!_wcsicmp(path, want)) {
      if (hits.n == hits.cap) { hits.cap = hits.cap ? hits.cap * 2 : 4; hits.at = realloc(hits.at, hits.cap * sizeof *hits.at); }
      hits.at[hits.n++] = all.at[i];
    }
  }
  return hits;
}

static IDispatch *create_simatic(void) {
  CLSID cls; IDispatch *s = NULL; HRESULT hr;
  if (FAILED(hr = CoInitialize(NULL))) finish(0, L"CoInitialize: 0x%08lx", (unsigned long)hr);
  if (FAILED(hr = CLSIDFromProgID(L"Simatic.Simatic", &cls))) finish(0, L"Simatic.Simatic is not registered (STEP 7 missing?): 0x%08lx", (unsigned long)hr);
  if (FAILED(hr = CoCreateInstance(&cls, NULL, CLSCTX_INPROC_SERVER, &IID_IDispatch, (void **)&s)))
    finish(0, L"Simatic.Simatic not created: 0x%08lx", (unsigned long)hr);
  return s;
}

/* GenerateSource(file, 0): STEP 7 writes the block's STL source. */
static HRESULT generate(IDispatch *block, const wchar_t *file) {
  VARIANT a[2];
  DeleteFileW(file);
  a[1].vt = VT_BSTR; a[1].bstrVal = SysAllocString(file);
  a[0].vt = VT_I4; a[0].lVal = 0;
  HRESULT hr = call(block, L"GenerateSource", DISPATCH_METHOD, a, 2, NULL);
  SysFreeString(a[1].bstrVal);
  if (SUCCEEDED(hr) && GetFileAttributesW(file) == INVALID_FILE_ATTRIBUTES) { wcscpy(g_err, L"no file written"); return E_FAIL; }
  return hr;
}

/* S7Source.Export(file): STEP 7 writes the source's text (SCL or STL). */
static HRESULT export_source(IDispatch *src, const wchar_t *file) {
  VARIANT a[1];
  DeleteFileW(file);
  a[0].vt = VT_BSTR; a[0].bstrVal = SysAllocString(file);
  HRESULT hr = call(src, L"Export", DISPATCH_METHOD, a, 1, NULL);
  SysFreeString(a[0].bstrVal);
  if (SUCCEEDED(hr) && GetFileAttributesW(file) == INVALID_FILE_ATTRIBUTES) { wcscpy(g_err, L"no file written"); return E_FAIL; }
  return hr;
}

/* An S7 block name: OB/FB/FC/DB/UDT and digits. */
static int is_block(const wchar_t *n) {
  const wchar_t *k[] = { L"UDT", L"OB", L"FB", L"FC", L"DB" };
  for (int i = 0; i < 5; i++) {
    size_t m = wcslen(k[i]);
    if (!wcsncmp(n, k[i], m) && n[m]) {
      const wchar_t *p = n + m;
      while (*p >= L'0' && *p <= L'9') p++;
      if (!*p) return 1;
    }
  }
  return 0;
}

static void prepare_out(const wchar_t *out) {
  wcsncpy(g_out, out, MAX_PATH - 1); g_out[MAX_PATH - 1] = 0; trim_path(g_out);
  /* the folder and its parents */
  wchar_t p[MAX_PATH]; wcscpy(p, g_out);
  for (wchar_t *c = p + 3; *c; c++) if (*c == L'\\') { *c = 0; CreateDirectoryW(p, NULL); *c = L'\\'; }
  CreateDirectoryW(p, NULL);
}

static void check_bits(void) {
  if (sizeof(void *) != 4) finish(0, L"not a 32-bit helper: STEP 7's COM servers are 32-bit");
}

/* The Windows version this process sees: 6.2 without a manifest (the E6 condition), 10.0 with one. */
static wchar_t *seen_os(wchar_t *buf, int len) {
  OSVERSIONINFOW os; memset(&os, 0, sizeof os); os.dwOSVersionInfoSize = sizeof os;
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wdeprecated-declarations"
  GetVersionExW(&os);
#pragma GCC diagnostic pop
  swprintf(buf, len, L"%lu.%lu", os.dwMajorVersion, os.dwMinorVersion);
  return buf;
}
