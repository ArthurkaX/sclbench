using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace S7Tia
{
    static class Json
    {
        public static object Parse(string text)
        {
            if (text == null) throw new FormatException("null json");
            int pos = 0;
            object val = ReadValue(text, ref pos);
            SkipWs(text, ref pos);
            if (pos != text.Length) throw new FormatException("trailing characters at " + pos);
            return val;
        }

        public static string Stringify(object val)
        {
            var sb = new StringBuilder();
            WriteValue(sb, val);
            return sb.ToString();
        }

        static void SkipWs(string s, ref int p)
        {
            while (p < s.Length && (s[p] == ' ' || s[p] == '\t' || s[p] == '\r' || s[p] == '\n')) p++;
        }

        static object ReadValue(string s, ref int p)
        {
            SkipWs(s, ref p);
            if (p >= s.Length) throw new FormatException("unexpected end of json");
            char c = s[p];
            if (c == '{') return ReadObject(s, ref p);
            if (c == '[') return ReadArray(s, ref p);
            if (c == '"') return ReadString(s, ref p);
            if (c == 't') { Expect(s, ref p, "true"); return true; }
            if (c == 'f') { Expect(s, ref p, "false"); return false; }
            if (c == 'n') { Expect(s, ref p, "null"); return null; }
            if (c == '-' || (c >= '0' && c <= '9')) return ReadNumber(s, ref p);
            throw new FormatException("unexpected char '" + c + "' at " + p);
        }

        static void Expect(string s, ref int p, string lit)
        {
            if (p + lit.Length > s.Length || string.CompareOrdinal(s, p, lit, 0, lit.Length) != 0)
                throw new FormatException("expected " + lit + " at " + p);
            p += lit.Length;
        }

        static Dictionary<string, object> ReadObject(string s, ref int p)
        {
            var d = new Dictionary<string, object>(StringComparer.Ordinal);
            p++;
            SkipWs(s, ref p);
            if (p < s.Length && s[p] == '}') { p++; return d; }
            while (true)
            {
                SkipWs(s, ref p);
                if (p >= s.Length || s[p] != '"') throw new FormatException("expected key string at " + p);
                string key = ReadString(s, ref p);
                SkipWs(s, ref p);
                if (p >= s.Length || s[p] != ':') throw new FormatException("expected ':' at " + p);
                p++;
                d[key] = ReadValue(s, ref p);
                SkipWs(s, ref p);
                if (p < s.Length && s[p] == '}') { p++; return d; }
                if (p >= s.Length || s[p] != ',') throw new FormatException("expected ',' or '}' at " + p);
                p++;
            }
        }

        static List<object> ReadArray(string s, ref int p)
        {
            var list = new List<object>();
            p++;
            SkipWs(s, ref p);
            if (p < s.Length && s[p] == ']') { p++; return list; }
            while (true)
            {
                list.Add(ReadValue(s, ref p));
                SkipWs(s, ref p);
                if (p < s.Length && s[p] == ']') { p++; return list; }
                if (p >= s.Length || s[p] != ',') throw new FormatException("expected ',' or ']' at " + p);
                p++;
            }
        }

        static string ReadString(string s, ref int p)
        {
            p++;
            var sb = new StringBuilder();
            while (p < s.Length)
            {
                char c = s[p++];
                if (c == '"') return sb.ToString();
                if (c != '\\') { sb.Append(c); continue; }
                if (p >= s.Length) throw new FormatException("unterminated escape");
                char e = s[p++];
                switch (e)
                {
                    case '"': sb.Append('"'); break;
                    case '\\': sb.Append('\\'); break;
                    case '/': sb.Append('/'); break;
                    case 'b': sb.Append('\b'); break;
                    case 'f': sb.Append('\f'); break;
                    case 'n': sb.Append('\n'); break;
                    case 'r': sb.Append('\r'); break;
                    case 't': sb.Append('\t'); break;
                    case 'u':
                        if (p + 4 > s.Length) throw new FormatException("bad unicode escape");
                        sb.Append((char)int.Parse(s.Substring(p, 4), NumberStyles.HexNumber, CultureInfo.InvariantCulture));
                        p += 4;
                        break;
                    default: throw new FormatException("bad escape \\" + e);
                }
            }
            throw new FormatException("unterminated string");
        }

        static object ReadNumber(string s, ref int p)
        {
            int start = p;
            if (s[p] == '-') p++;
            while (p < s.Length && s[p] >= '0' && s[p] <= '9') p++;
            bool isReal = false;
            if (p < s.Length && s[p] == '.') { isReal = true; p++; while (p < s.Length && s[p] >= '0' && s[p] <= '9') p++; }
            if (p < s.Length && (s[p] == 'e' || s[p] == 'E'))
            {
                isReal = true; p++;
                if (p < s.Length && (s[p] == '+' || s[p] == '-')) p++;
                while (p < s.Length && s[p] >= '0' && s[p] <= '9') p++;
            }
            string raw = s.Substring(start, p - start);
            if (isReal) return double.Parse(raw, CultureInfo.InvariantCulture);
            return long.Parse(raw, CultureInfo.InvariantCulture);
        }

        static void WriteValue(StringBuilder sb, object val)
        {
            if (val == null) { sb.Append("null"); return; }
            if (val is bool b) { sb.Append(b ? "true" : "false"); return; }
            if (val is string str) { WriteString(sb, str); return; }
            if (val is int i) { sb.Append(i.ToString(CultureInfo.InvariantCulture)); return; }
            if (val is long l) { sb.Append(l.ToString(CultureInfo.InvariantCulture)); return; }
            if (val is uint u) { sb.Append(u.ToString(CultureInfo.InvariantCulture)); return; }
            if (val is ulong ul) { sb.Append(ul.ToString(CultureInfo.InvariantCulture)); return; }
            if (val is double d) { sb.Append(d.ToString("R", CultureInfo.InvariantCulture)); return; }
            if (val is IDictionary dict)
            {
                sb.Append('{');
                bool first = true;
                foreach (DictionaryEntry e in dict)
                {
                    if (!first) sb.Append(',');
                    first = false;
                    WriteString(sb, Convert.ToString(e.Key, CultureInfo.InvariantCulture));
                    sb.Append(':');
                    WriteValue(sb, e.Value);
                }
                sb.Append('}');
                return;
            }
            if (val is IEnumerable seq)
            {
                sb.Append('[');
                bool first = true;
                foreach (object item in seq)
                {
                    if (!first) sb.Append(',');
                    first = false;
                    WriteValue(sb, item);
                }
                sb.Append(']');
                return;
            }
            WriteString(sb, Convert.ToString(val, CultureInfo.InvariantCulture));
        }

        static void WriteString(StringBuilder sb, string s)
        {
            sb.Append('"');
            foreach (char c in s)
            {
                switch (c)
                {
                    case '"': sb.Append("\\\""); break;
                    case '\\': sb.Append("\\\\"); break;
                    case '\b': sb.Append("\\b"); break;
                    case '\f': sb.Append("\\f"); break;
                    case '\n': sb.Append("\\n"); break;
                    case '\r': sb.Append("\\r"); break;
                    case '\t': sb.Append("\\t"); break;
                    default:
                        if (c < 0x20) sb.Append("\\u").Append(((int)c).ToString("x4", CultureInfo.InvariantCulture));
                        else sb.Append(c);
                        break;
                }
            }
            sb.Append('"');
        }
    }
}
