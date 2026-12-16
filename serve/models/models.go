// Package models is the relational projection of the intent tree: the rows the
// admin panel reads and, through the tree's own operations, writes.
//
// The tree is one committed document (strategy/tree.json) and a row here is
// derived from it. A row whose document does not exist is a bug: from that
// point on a replay cannot reproduce it.
package models

import (
	"strconv"
	"time"
)

// User is the person who opens the panel.
type User struct {
	ID            int64     `json:"id"`
	Name          string    `json:"name"`
	Email         string    `json:"email"`
	Password      string    `json:"-"`
	RememberToken *string   `json:"-"`
	CreatedAt     time.Time `json:"created_at"`
	UpdatedAt     time.Time `json:"updated_at"`
}

// AuthIdentifier is the id the session stores and finds the user by.
func (u User) AuthIdentifier() string { return strconv.FormatInt(u.ID, 10) }

// AuthPassword is the hash authentication checks a login against.
func (u User) AuthPassword() string { return u.Password }

// AuthRememberToken is the remember-me token, or "" when there is none.
func (u User) AuthRememberToken() string {
	if u.RememberToken == nil {
		return ""
	}
	return *u.RememberToken
}

// Goal is the outcome the tree serves: one per tree.
type Goal struct {
	ID        int64     `json:"id"`
	Key       string    `json:"key" db:",default"`
	Statement string    `json:"statement"`
	Measure   string    `json:"measure" db:",default"`
	Horizon   string    `json:"horizon" db:",default"`
	Status    string    `json:"status" db:",default"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

// TableName is the table the projection reads.
func (Goal) TableName() string { return "strategy_goals" }

// Opportunity is a problem in the way of the goal.
type Opportunity struct {
	ID        int64     `json:"id"`
	Key       string    `json:"key" db:",default"`
	Statement string    `json:"statement"`
	Status    string    `json:"status" db:",default"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

// TableName is the table the projection reads.
func (Opportunity) TableName() string { return "strategy_opportunities" }

// Solution is a bet: what would answer one opportunity.
type Solution struct {
	ID          int64     `json:"id"`
	Key         string    `json:"key" db:",default"`
	Opportunity string    `json:"opportunity"`
	Statement   string    `json:"statement"`
	Bet         string    `json:"bet" db:",default"`
	Status      string    `json:"status" db:",default"`
	CreatedAt   time.Time `json:"created_at"`
	UpdatedAt   time.Time `json:"updated_at"`
}

// TableName is the table the projection reads.
func (Solution) TableName() string { return "strategy_solutions" }

// Experiment is a slice: the smallest test of one bet.
type Experiment struct {
	ID        int64     `json:"id"`
	Key       string    `json:"key" db:",default"`
	Solution  string    `json:"solution"`
	Statement string    `json:"statement"`
	Journey   string    `json:"journey" db:",default"`
	Measure   string    `json:"measure" db:",default"`
	Stage     string    `json:"stage" db:",default"`
	Mode      string    `json:"mode" db:",default"`
	Status    string    `json:"status" db:",default"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

// TableName is the table the projection reads.
func (Experiment) TableName() string { return "strategy_experiments" }

// Evidence is what was attached to a node: a reference and what it showed.
type Evidence struct {
	ID        int64     `json:"id"`
	Node      string    `json:"node"`
	Kind      string    `json:"kind"`
	Reference string    `json:"reference"`
	Note      string    `json:"note" db:",default"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

// TableName is the table the projection reads.
func (Evidence) TableName() string { return "strategy_evidence" }
