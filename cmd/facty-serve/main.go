// Command facty-serve is the dashboard: the Halogen admin panel over the
// intent tree, and the read-only screens that show what the gate decided.
//
//	facty-serve                 serve on 127.0.0.1:8080
//	facty-serve migrate         run the migrations
//	facty-serve <command>       any command the application registers, such as
//	                            halogen:doctor or make:halogen-user
package main

import (
	"fmt"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"strings"

	laravel "go.laravel.com"

	"facty.dev/facty/serve"
)

func main() {
	root := serve.Root()
	// The panel reads and writes rows, so the database is a default rather than a
	// demand: a checkout with no DATABASE_URL gets a SQLite file beside its other
	// machine-local state.
	if os.Getenv("DATABASE_URL") == "" {
		if err := os.Setenv("DATABASE_URL", "sqlite://"+filepath.Join(mustAbs(root), ".facty", "serve.sqlite")); err != nil {
			fmt.Fprintln(os.Stderr, "facty-serve:", err)
			os.Exit(1)
		}
	}

	// A command this application registers (migrate, halogen:doctor,
	// make:halogen-user) is the framework's to run.
	if len(os.Args) > 1 && !strings.HasPrefix(os.Args[1], "-") {
		laravel.Run(serve.Options(root))
		return
	}

	address := os.Getenv("FACTY_SERVE_ADDR")
	if address == "" {
		address = "127.0.0.1:8080"
	}
	host, port, err := net.SplitHostPort(address)
	if err != nil {
		fmt.Fprintln(os.Stderr, "facty-serve: FACTY_SERVE_ADDR is not host:port:", err)
		os.Exit(1)
	}

	// The framework refuses a Host header it was not told to trust, and its
	// APP_URL defaults to http://localhost — so print the name that works, and
	// treat a loopback bind as the local environment it is. Both settings are
	// read when the application is built, so they are set before it is.
	shown := "http://" + address
	if host == "127.0.0.1" || host == "::1" {
		shown = "http://localhost:" + port
		if os.Getenv("APP_ENV") == "" {
			_ = os.Setenv("APP_ENV", "local") // a default, and the process is starting
		}
	}
	handler, err := serve.Handler(root)
	if err != nil {
		fmt.Fprintln(os.Stderr, "facty-serve:", err)
		os.Exit(1)
	}
	fmt.Println("facty-serve on " + shown)
	fmt.Println("  /admin — the Halogen panel over the intent tree")
	if err := http.ListenAndServe(address, handler); err != nil {
		fmt.Fprintln(os.Stderr, "facty-serve:", err)
		os.Exit(1)
	}
}

func mustAbs(path string) string {
	abs, err := filepath.Abs(path)
	if err != nil {
		return path
	}
	return abs
}
