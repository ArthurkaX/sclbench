using System;
using System.Collections;
using System.Collections.Generic;
using System.Reflection;

namespace S7Tia
{
    /// <summary>
    /// Writes a tag comment through the V18 Openness shape:
    /// PlcTag.Comment (read-only MultilingualText) -> Comment.Items (enumerable)
    /// -> each MultilingualTextItem.Text (writable string). Language is read-only.
    /// </summary>
    public static class TagCommentWriter
    {
        static string OneLine(string text)
        {
            return (text ?? "").Replace('\r', ' ').Replace('\n', ' ').Trim();
        }

        static Exception Unwrap(Exception ex)
        {
            while (ex is TargetInvocationException tie && tie.InnerException != null)
                ex = tie.InnerException;
            return ex;
        }

        static object GetProperty(object target, string name, string owner)
        {
            if (target == null)
                throw new InvalidOperationException(owner + " is null");
            var prop = target.GetType().GetProperty(name, BindingFlags.Public | BindingFlags.Instance);
            if (prop == null)
                throw new InvalidOperationException(owner + "." + name + " property not found");
            try
            {
                return prop.GetValue(target, null);
            }
            catch (Exception ex)
            {
                throw new InvalidOperationException(owner + "." + name + ": " + OneLine(Unwrap(ex).Message));
            }
        }

        public static void Set(object tag, string comment)
        {
            if (tag == null)
                throw new InvalidOperationException("tag is null");
            if (string.IsNullOrEmpty(comment)) return;

            object multilingual = GetProperty(tag, "Comment", "PlcTag");
            if (multilingual == null)
                throw new InvalidOperationException("PlcTag.Comment is null");
            object itemsObj = GetProperty(multilingual, "Items", "MultilingualText");
            if (!(itemsObj is IEnumerable items))
                throw new InvalidOperationException("Comment.Items is not enumerable");

            int count = 0;
            var errors = new List<string>();
            foreach (object item in items)
            {
                int index = count++;
                if (item == null)
                {
                    errors.Add("Comment.Items[" + index + "] is null");
                    continue;
                }
                var textProp = item.GetType().GetProperty("Text", BindingFlags.Public | BindingFlags.Instance);
                if (textProp == null)
                {
                    errors.Add("Comment.Items[" + index + "].Text property not found");
                    continue;
                }
                if (textProp.PropertyType != typeof(string) || !textProp.CanWrite)
                {
                    errors.Add("Comment.Items[" + index + "].Text is not a writable string");
                    continue;
                }
                try
                {
                    textProp.SetValue(item, comment, null);
                }
                catch (Exception ex)
                {
                    errors.Add("Comment.Items[" + index + "].Text: " + OneLine(Unwrap(ex).Message));
                }
            }
            if (count == 0)
                throw new InvalidOperationException("Comment.Items is empty");
            if (errors.Count > 0)
                throw new InvalidOperationException(string.Join("; ", errors));
        }
    }
}
