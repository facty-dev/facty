package selftest

import (
	"path/filepath"
	"testing"
)

// The acceptance test: the seven signed bundles replays to their expected
// verdicts. The same table is what `facty selftest` prints.
func TestEverySignedBundleReplaysToItsExpectedVerdict(t *testing.T) {
	if len(Cases) != 7 {
		t.Fatalf("the contract is seven cases, this table has %d", len(Cases))
	}
	root := filepath.Join("..", "..", "bundles")
	for _, c := range Cases {
		t.Run(c.Name, func(t *testing.T) {
			if err := Replay(root, c); err != nil {
				t.Fatal(err)
			}
		})
	}
}
