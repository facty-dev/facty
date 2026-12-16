package gate

import (
	"regexp"
	"strconv"
	"strings"
)

// Touched is one file a patch touches, with the line numbers on each side.
//
// A hunk header is the only place the numbering comes from: `@@ -a,b +c,d @@`
// means the old file resumes at a and the new one at c, and every following
// line advances one of them. Anything that is not a hunk body is ignored,
// including the `\ No newline at end of file` marker, which belongs to no line.
type Touched struct {
	Path    string
	Added   []int
	Removed []int
}

// Touches says whether any added line falls in this inclusive range, which is
// how a symbol's span is matched against a change.
func (t Touched) Touches(start, end int) bool {
	for _, line := range t.Added {
		if line >= start && line <= end {
			return true
		}
	}
	return false
}

var hunkRe = regexp.MustCompile(`^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@`)

// TouchedLines is every file the patch touches, with the lines each adds and
// takes away.
func TouchedLines(diff string) []Touched {
	var files []Touched
	oldLine, newLine := 0, 0
	inHunk := false
	for _, line := range strings.Split(diff, "\n") {
		switch {
		case strings.HasPrefix(line, "diff --git"):
			path := line
			if at := strings.LastIndex(line, " b/"); at >= 0 {
				path = line[at+3:]
			}
			files = append(files, Touched{Path: path})
			inHunk = false
		case strings.HasPrefix(line, "@@"):
			if m := hunkRe.FindStringSubmatch(line); m != nil {
				oldLine, _ = strconv.Atoi(m[1])
				newLine, _ = strconv.Atoi(m[2])
				inHunk = true
			} else {
				inHunk = false
			}
		case inHunk && len(files) > 0:
			file := &files[len(files)-1]
			if strings.HasPrefix(line, "+++") || strings.HasPrefix(line, "---") {
				continue
			}
			if len(line) == 0 {
				continue
			}
			switch line[0] {
			case '+':
				file.Added = append(file.Added, newLine)
				newLine++
			case '-':
				file.Removed = append(file.Removed, oldLine)
				oldLine++
			case ' ':
				oldLine++
				newLine++
			}
		}
	}
	var kept []Touched
	for _, file := range files {
		if len(file.Added) > 0 || len(file.Removed) > 0 {
			kept = append(kept, file)
		}
	}
	return kept
}
