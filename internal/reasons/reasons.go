// Package reasons is the registry for human-facing output: every reason the
// gate can emit, with the positive phrasing of the condition it checks.
//
// Trace codes (R1, R5, R9) are compact keys for a benchmark's vocabulary.
// Anything a person reads carries the plain-language condition instead, and an
// unregistered slug reaches a reader as itself, which is what keeps a missing
// entry visible rather than looking like a name.
package reasons

// Condition is the claim stated positively: what passing the check means.
func Condition(codeOrSlug string) string {
	switch codeOrSlug {
	case "unparseable-changeset", "R9":
		return "Changeset parses"
	case "hollow-test", "R1":
		return "Tests have real assertions"
	case "description-mismatch", "R5-desc":
		return "Description matches the diff"
	case "uncovered-source-change", "R5-coverage":
		return "Source changes are covered"
	case "unexplained-file":
		return "Every changed file belongs to a known tree"
	case "untested-change":
		return "Tests reach the code they cover"
	case "blast-radius":
		return "A change stays small enough to review on its own"
	case "no-suite":
		return "The repository has a test suite"
	case "partial-index":
		return "The index read every file"
	case "contradicts-settled":
		return "A change agrees with what this repository has already decided"
	case "config-only-exemption":
		return "Genuine code changes (not just config)"
	}
	return codeOrSlug
}

// Remedy is what to do about a fired reason, in one sentence.
func Remedy(codeOrSlug string) string {
	switch codeOrSlug {
	case "unparseable-changeset", "R9":
		return "Added lines orphan closers, so the post-patch file cannot be parsed. Fix the construct before review."
	case "hollow-test", "R1":
		return "Test files are touched but no assertion is added. Add real assertions or drop the test changes."
	case "description-mismatch", "R5-desc":
		return "The pull request says one thing and the diff does another. Align the description with what changes."
	case "uncovered-source-change", "R5-coverage":
		return "A changed source file is exercised by no changed test and is not part of the described change. Cover it or take it out."
	case "unexplained-file":
		return "Move it under a known tree, or say in the description what it is."
	case "untested-change":
		return "Add a test that reaches the symbol, or say in the description why it needs none. The reach is an import edge, so naming the symbol in a test is not enough."
	case "blast-radius":
		return "Ask for a reviewer who knows the callers, or split the change so the shared symbol moves on its own."
	case "no-suite":
		return "Name the test tree and the files in it. Until a test file parses, whether a change is tested is unknown rather than false."
	case "partial-index":
		return "Fix the file that would not parse, or the parser. An absence claim over a file nobody read is a guess."
	case "contradicts-settled":
		return "Say in the description what is different from the earlier decision, or bring the change into line with it."
	case "config-only-exemption":
		return "The change touches code, so an exemption that only covers configuration does not apply to it. Nothing to fix unless the code is unintended."
	}
	return codeOrSlug
}

// Title is the one line a reviewer reads.
func Title(codeOrSlug string) string {
	switch codeOrSlug {
	case "unparseable-changeset", "R9":
		return "The changeset does not parse"
	case "hollow-test", "R1":
		return "The pull request's tests assert nothing"
	case "description-mismatch", "R5-desc":
		return "The description does not match the diff"
	case "uncovered-source-change", "R5-coverage":
		return "A source change is not accounted for"
	case "unexplained-file":
		return "A code file sits outside every tree the repository has"
	case "untested-change":
		return "A changed symbol no test reaches"
	case "blast-radius":
		return "A change to a symbol many files import"
	case "no-suite":
		return "No test file could be indexed"
	case "partial-index":
		return "Some files could not be read"
	case "contradicts-settled":
		return "A change re-touches code an earlier verdict refused"
	case "config-only-exemption":
		return "A change nobody has said is only configuration"
	}
	return codeOrSlug
}

// Falsifier is the evidence that would retire the claim.
func Falsifier(codeOrSlug string) string {
	switch codeOrSlug {
	case "unparseable-changeset", "R9":
		return "every added bracket and quote closing in the post-patch file"
	case "hollow-test", "R1":
		return "a changed test line that could fail — an assertion call or a data entry"
	case "description-mismatch", "R5-desc":
		return "a description that says what the diff does"
	case "uncovered-source-change", "R5-coverage":
		return "a changed test, or a described change, that exercises the file"
	case "unexplained-file":
		return "a path under a tree the repository knows, or a description that names the file"
	case "untested-change":
		return "a test that imports the module, or names the package, the symbol is in"
	case "blast-radius":
		return "nothing else importing the file"
	case "no-suite":
		return "a test file the index can read"
	case "config-only-exemption":
		return "every changed path matching a configuration pattern"
	case "partial-index":
		return "every file the walk finds parsing, so nothing is left unread"
	case "contradicts-settled":
		return "a settled verdict on that path that agreed with this change"
	}
	return codeOrSlug
}

// Slugs is every reason the registry knows, in a settled order.
func Slugs() []string {
	return []string{
		"blast-radius",
		"config-only-exemption",
		"contradicts-settled",
		"description-mismatch",
		"hollow-test",
		"no-suite",
		"partial-index",
		"uncovered-source-change",
		"unexplained-file",
		"unparseable-changeset",
		"untested-change",
	}
}
