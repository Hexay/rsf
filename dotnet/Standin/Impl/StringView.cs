using System;
using System.Collections.Generic;

namespace Facepunch
{
    /// A slice of a string (`_source[_start.._end]`).
    public partial struct StringView
    {
        public string _source { get; set; }
        public int _start { get; set; }
        public int _end { get; set; }

        public StringView(string source) : this(source, 0, source?.Length ?? 0) { }
        public StringView(string source, int start) : this(source, start, (source?.Length ?? 0) - start) { }

        public StringView(string source, int start, int length)
        {
            _source = source ?? "";
            _start = start;
            _end = start + length;
        }

        public int Length => _end - _start;
        public char this[int index] => _source[_start + index];

        ReadOnlySpan<char> Span => (_source ?? "").AsSpan(_start, Length);

        public static implicit operator StringView(string source) => new StringView(source);
        public static implicit operator ReadOnlySpan<char>(StringView view) => view.Span;
        public static implicit operator ReadOnlyMemory<char>(StringView view) => (view._source ?? "").AsMemory(view._start, view.Length);
        public static explicit operator string(StringView view) => view.ToString();

        public override string ToString() => _source == null ? "" : _start == 0 && _end == _source.Length ? _source : _source.Substring(_start, Length);
        public override int GetHashCode() => string.GetHashCode(Span);
        public override bool Equals(object obj) => obj is StringView v ? Equals(v) : obj is string s && Equals(s);
        public bool Equals(string other) => Span.SequenceEqual(other);
        public bool Equals(string other, StringComparison comparisonOptions) => Span.Equals(other, comparisonOptions);
        public bool Equals(StringView otherSv) => Span.SequenceEqual(otherSv.Span);
        public bool Equals(StringView otherSv, StringComparison comparisonOptions) => Span.Equals(otherSv.Span, comparisonOptions);
        public static bool operator ==(StringView left, StringView right) => left.Equals(right);
        public static bool operator !=(StringView left, StringView right) => !left.Equals(right);

        public bool StartsWith(StringView other) => Span.StartsWith(other.Span);
        public bool StartsWith(StringView other, StringComparison comp) => Span.StartsWith(other.Span, comp);
        public bool EndsWith(StringView other) => Span.EndsWith(other.Span);
        public bool EndsWith(StringView other, StringComparison comp) => Span.EndsWith(other.Span, comp);
        public StringView Substring(int offset) => new StringView(_source, _start + offset, Length - offset);
        public StringView Substring(int offset, int length) => new StringView(_source, _start + offset, length);
        public StringView Slice(int offset, int length) => Substring(offset, length);
        public bool Contains(StringView other) => Span.IndexOf(other.Span) >= 0;
        public int IndexOf(StringView other) => Span.IndexOf(other.Span);
        public int IndexOf(char other) => Span.IndexOf(other);

        public StringView Trim()
        {
            var s = Span;
            int lead = s.Length - s.TrimStart().Length;
            return new StringView(_source, _start + lead, s.Trim().Length);
        }

        public partial class ComparerIgnoreCase
        {
            public static ComparerIgnoreCase Instance { get; set; } = new ComparerIgnoreCase(default(Rsf.Standin.Chain));
            public ComparerIgnoreCase() : base() { }
            public override bool Equals(StringView x, StringView y) => x.Equals(y, StringComparison.OrdinalIgnoreCase);
            public override int GetHashCode(StringView obj) => string.GetHashCode(obj.Span, StringComparison.OrdinalIgnoreCase);
        }
    }
}
