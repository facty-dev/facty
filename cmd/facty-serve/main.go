// Command facty-serve is the dashboard: the pages that show what the gate
// decided, and the queue a person works from.
package main

import (
	"fmt"
	"net"
	"net/http"
	"os"

	"facty.dev/facty/serve"
)

func main() {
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
	// APP_URL defaults to http://localhost — so `127.0.0.1` is a 400 while
	// `localhost` is a 200. Two things follow: print the name that works, and
	// treat a loopback bind as the local environment it is, where the check is
	// skipped so either name answers.
	shown := "http://" + address
	if host == "127.0.0.1" || host == "::1" {
		shown = "http://localhost:" + port
		if os.Getenv("APP_ENV") == "" {
			os.Setenv("APP_ENV", "local")
		}
	}
	// Configured before the application is built: the framework reads APP_ENV
	// when it constructs the config, so setting it afterwards changes nothing.
	handler, err := serve.Handler(serve.Root())
	if err != nil {
		fmt.Fprintln(os.Stderr, "facty-serve:", err)
		os.Exit(1)
	}
	fmt.Println("facty-serve on " + shown)
	if err := http.ListenAndServe(address, handler); err != nil {
		fmt.Fprintln(os.Stderr, "facty-serve:", err)
		os.Exit(1)
	}
}
