// Command facty-serve is the dashboard: the pages that show what the gate
// decided, and the queue a person works from.
package main

import (
	"fmt"
	"net/http"
	"os"

	"facty.dev/facty/serve"
)

func main() {
	handler, err := serve.Handler(serve.Root())
	if err != nil {
		fmt.Fprintln(os.Stderr, "facty-serve:", err)
		os.Exit(1)
	}
	address := os.Getenv("FACTY_SERVE_ADDR")
	if address == "" {
		address = "127.0.0.1:8080"
	}
	fmt.Println("facty-serve on http://" + address)
	if err := http.ListenAndServe(address, handler); err != nil {
		fmt.Fprintln(os.Stderr, "facty-serve:", err)
		os.Exit(1)
	}
}
