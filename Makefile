# Facty — the review gate that shows its work.
#
# One Rust workspace (rust/), one binary (facty), no database and no server.
# The product path: adopt a repository, gate its pull requests, calibrate on
# its merged history, sign packs, replay any decision.
#
# ── Quick start ──────────────────────────────────────────────────────────────
#
#   make build        # cargo build --release (rust/)
#   make selftest     # acceptance: every signed bundle, asserted + replayed
#   make e2e-rust     # the launch path, no network
#   make gate CASE=<dir> ONTOLOGY=<file>
#
# See docs/QUICKSTART.md and docs/discovery/roadmap-mvp-rust.md.

# ── Help ─────────────────────────────────────────────────────────────────────
.PHONY: help info build test lint cases selftest e2e-rust gate adopt

help:
	@echo "Facty — review pull requests with a deterministic verdict"
	@echo ""
	@echo "  make build              cargo build --release (one binary, rust/)"
	@echo "  make test               cargo test --workspace"
	@echo "  make lint               fmt --check + clippy -D warnings"
	@echo "  make cases              ./facty cases — the signed bundles"
	@echo "  make selftest           ./facty selftest — every signed bundle, replayed"
	@echo "  make e2e-rust           the launch path end to end, no network"
	@echo "  make gate CASE=<dir> ONTOLOGY=<file>"
	@echo ""
	@echo "  make asset-status · sdlc-status · sdlc-new FEATURE=<slug> · audit-trail"

info:
	@echo "rust:      $$(rustc --version 2>/dev/null || echo 'not found')"
	@echo "cargo:     $$(cargo --version 2>/dev/null || echo 'not found')"
	@echo "facty:     $$(./facty --version 2>/dev/null || echo 'not built — make build')"

build:
	cargo build --release --manifest-path rust/Cargo.toml

test:
	cargo test --workspace --manifest-path rust/Cargo.toml

lint:
	cargo fmt --all --manifest-path rust/Cargo.toml --check
	cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings

cases:
	./facty cases

selftest: build
	./facty selftest

# The launch path, no network: adopt, gate, abstain, explain, sign.
e2e-rust: build
	bash scripts/e2e-rust.sh

gate:
	@test -n "$(CASE)" || { echo "usage: make gate CASE=<case-dir> ONTOLOGY=<ontology.json>"; exit 1; }
	./facty gate "$(CASE)" --ontology "$(ONTOLOGY)"

adopt: build
	@test -n "$(REPO)" || { echo "usage: make adopt REPO=<checkout> [REMOTE=owner/repo]"; exit 1; }
	./facty adopt "$(REPO)" $(if $(REMOTE),--remote $(REMOTE),)

# ── Agentic Runtime (SDLC) ──────────────────────────────────────────────────
# Asset-oriented SDLC: OST → PRD → BDD → Implementation → ADRs
# See docs/ASSET-MODEL.md and docs/prd/ for details.

ASSET_DIR   = assets
GRAPH_FILE  = $(ASSET_DIR)/graph.json
AUDIT_FILE  = .agentic/audit.jsonl

.PHONY: asset-init asset-status asset-lineage asset-materialize
.PHONY: agent-decision agent-coding sdlc-start sdlc-status
.PHONY: rules-eval rules-test audit-trail audit-verify

# Initialize the asset graph
asset-init:
	@mkdir -p $(ASSET_DIR)/schemas $(ASSET_DIR)/materialized
	@mkdir -p .agentic/messages/{decision-to-coding,coding-to-decision,human-review}
	@mkdir -p .agentic/rules
	@if [ ! -f $(GRAPH_FILE) ]; then \
		echo '{ "version": "1.0", "nodes": {}, "edges": [] }' > $(GRAPH_FILE); \
		echo "Initialized asset graph: $(GRAPH_FILE)"; \
	else \
		echo "Asset graph already exists: $(GRAPH_FILE)"; \
	fi
	@if [ ! -f $(AUDIT_FILE) ]; then \
		touch $(AUDIT_FILE); \
		echo "Initialized audit trail: $(AUDIT_FILE)"; \
	fi

# Show asset graph status
asset-status:
	@if [ -f $(GRAPH_FILE) ]; then \
		jq . $(GRAPH_FILE) 2>/dev/null || cat $(GRAPH_FILE); \
	else \
		echo "No asset graph. Run: make asset-init"; \
	fi

# Show lineage for an asset
asset-lineage:
	@if [ -z "$(KEY)" ]; then \
		echo "Usage: make asset-lineage KEY=<asset-key>"; \
		exit 1; \
	fi
	@jq --arg key "$(KEY)" '.nodes[$key] // "Asset not found: $(KEY)"' $(GRAPH_FILE) 2>/dev/null || cat $(GRAPH_FILE)

# Materialize an asset (manual)
asset-materialize:
	@if [ -z "$(KEY)" ] || [ -z "$(FILE)" ]; then \
		echo "Usage: make asset-materialize KEY=<asset-key> FILE=<path>"; \
		exit 1; \
	fi
	@./scripts/asset.sh materialize "$(KEY)" "$(FILE)" 2>/dev/null || \
		echo "TODO: scripts/asset.sh not yet implemented (PRD-001)"
sdlc-start:
	@echo "Starting agentic SDLC locally..."
	@echo "Phases: Discovery → PRD → BDD → Implementation → Review → Merge"
	@echo ""
	@echo "1. Initialize:  make asset-init"
	@echo "2. Discovery:   make agent-decision PHASE=discovery TASK='Build OST from PR description'"
	@echo "3. PRD:         make agent-decision PHASE=prd TASK='Generate PRD from OST'"
	@echo "4. BDD:         make agent-decision PHASE=bdd TASK='Generate specs from PRD'"
	@echo "5. Implement:   make agent-coding TASK=.agentic/messages/decision-to-coding/001-task.md"
	@echo "6. Review:      make agent-decision PHASE=review TASK='Review code and record ADRs'"
	@echo ""
	@echo "Or in CI/CD: label a PR with 'sdlc'"

# ── Pack factory (the meta-Facty loop) ─────────────────────────────────────
# Author a pack (a domain's knowledge engine) with the Vibe CLI pack-author
# profile + ask_questions. The engine generates questions; the user answers;
# the LLM drafts the symbolic representations; the engine validates and signs.
# See the pack-factory skill.

.PHONY: pack-factory
audit-trail:
	@if [ -f $(AUDIT_FILE) ]; then \
		echo "═══ Audit Trail (Reification Stream) ═══"; \
		jq -c '{event_type, timestamp, actor: .actor.id, asset: .asset.key}' $(AUDIT_FILE) 2>/dev/null || cat $(AUDIT_FILE); \
	else \
		echo "No audit trail. Run: make asset-init"; \
	fi

# Verify audit trail integrity
audit-verify:
	@if [ -f $(AUDIT_FILE) ]; then \
		echo "Verifying audit trail integrity..."; \
		echo "TODO: Implement hash chain verification (PRD-004)"; \
	else \
		echo "No audit trail to verify."; \
	fi

# ── SDLC Phase targets (local simulation) ────────────────────────────────────

sdlc-discovery:
	@make agent-decision PHASE=discovery TASK='Build Opportunity Solution Tree from stakeholder input'

sdlc-prd:
	@make agent-decision PHASE=prd TASK='Generate PRD from approved OST'

sdlc-bdd:
	@make agent-decision PHASE=bdd TASK='Generate BDD specs from PRD'

sdlc-implement:
	@make agent-coding TASK=.agentic/messages/decision-to-coding/current-task.md

sdlc-review:
	@make agent-decision PHASE=review TASK='Review code, run tests, record ADRs'

# ── Git-Native Pipeline (SDLC branch management) ─────────────────────────────
# Branches are assets. Merges are materializations. PRs are gates.
# See docs/GIT-NATIVE-PIPELINE.md

.PHONY: sdlc-new sdlc-branch sdlc-merge sdlc-inject sdlc-status sdlc-list sdlc-simulate

FEATURE ?=

# Start new SDLC for a feature
sdlc-new:
	@if [ -z "$(FEATURE)" ]; then \
		echo "Usage: make sdlc-new FEATURE=<slug>"; \
		exit 1; \
	fi
	@./scripts/sdlc-branch.sh start "$(FEATURE)"

# Create a phase branch
sdlc-branch:
	@if [ -z "$(PHASE)" ] || [ -z "$(FEATURE)" ]; then \
		echo "Usage: make sdlc-branch PHASE=<ost|prd|bdd|impl> FEATURE=<slug>"; \
		exit 1; \
	fi
	@./scripts/sdlc-branch.sh branch "$(PHASE)" "$(FEATURE)"

# Merge a phase branch (with skip-ahead detection)
sdlc-merge:
	@if [ -z "$(PHASE)" ] || [ -z "$(FEATURE)" ]; then \
		echo "Usage: make sdlc-merge PHASE=<phase> FEATURE=<slug>"; \
		exit 1; \
	fi
	@./scripts/sdlc-branch.sh merge "$(PHASE)" "$(FEATURE)"

# Human injection: add your own asset file
sdlc-inject:
	@if [ -z "$(PHASE)" ] || [ -z "$(FEATURE)" ] || [ -z "$(FILE)" ]; then \
		echo "Usage: make sdlc-inject PHASE=<phase> FEATURE=<slug> FILE=<path>"; \
		exit 1; \
	fi
	@./scripts/sdlc-branch.sh inject "$(PHASE)" "$(FEATURE)" "$(FILE)"

# Show SDLC status
sdlc-status:
	@./scripts/sdlc-branch.sh status $(if $(FEATURE),"$(FEATURE)",)

# List all SDLC branches
sdlc-list:
	@./scripts/sdlc-branch.sh list

# Simulate full pipeline locally
sdlc-simulate:
	@if [ -z "$(FEATURE)" ]; then \
		echo "Usage: make sdlc-simulate FEATURE=<slug>"; \
		echo ""; \
		echo "This runs the full SDLC pipeline locally:"; \
		echo "  1. Create sdlc/ost/<feature> branch"; \
		echo "  2. Run decision agent (OST)"; \
		echo "  3. Merge to main → trigger PRD"; \
		echo "  4. Run decision agent (PRD)"; \
		echo "  5. Merge to main → trigger BDD"; \
		echo "  6. Run decision agent (BDD)"; \
		echo "  7. Merge to main → trigger implementation"; \
		echo "  8. Run coding agent (code + ADRs)"; \
		echo "  9. Merge to main → done"; \
		exit 1; \
	fi
	@echo "═══ Simulating SDLC for: $(FEATURE) ═══"
	@echo ""
	@echo "Step 1/9: Create OST branch"
	@./scripts/sdlc-branch.sh start "$(FEATURE)"
	@echo ""
	@echo "Step 2/9: Run decision agent (OST)"
	@echo "  → make agent-decision PHASE=discovery TASK='Build OST for $(FEATURE)'"
	@echo "  (simulated — run manually)"
	@echo ""
	@echo "Step 3/9: Merge OST → triggers PRD"
	@echo "  → make sdlc-merge PHASE=ost FEATURE=$(FEATURE)"
	@echo ""
	@echo "... (continue with prd, bdd, impl phases)"
	@echo ""
	@echo "Or run agents manually between merges."
	@echo "See: docs/GIT-NATIVE-PIPELINE.md"
