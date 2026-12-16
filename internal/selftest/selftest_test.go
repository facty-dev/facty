package selftest

import (
	"path/filepath"
	"testing"
)

// The acceptance test: the seven signed packs replays to their expected
// verdicts. The same table is what `facty selftest` prints.
func TestEverySignedPackReplaysToItsExpectedVerdict(t *testing.T) {
	if len(Cases) != 7 {
		t.Fatalf("the contract is seven cases, this table has %d", len(Cases))
	}
	root := filepath.Join("..", "..", "packs")
	for _, c := range Cases {
		t.Run(c.Name, func(t *testing.T) {
			if err := Replay(root, c); err != nil {
				t.Fatal(err)
			}
		})
	}
}
