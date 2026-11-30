package main

import (
	"fmt"
	"os"
	"os/exec"
	"runtime"
	"strconv"
	"strings"
	"time"
)

// Sanity threshold: Linux 0.01 release (1991-09-17).
// Timestamps older than this are bogus (epoch defaults, broken clocks).
const linuxEpoch int64 = 685065600

// getBirthTime gets the birth time of a single file via stat(1).
// Returns 0 if birth time is unavailable, unsupported, or the file doesn't exist.
func getBirthTime(path string) int64 {
	var args []string
	switch runtime.GOOS {
	case "linux":
		// GNU stat: -c %W = birth time as seconds since epoch (0 if unknown)
		args = []string{"-c", "%W", path}
	case "darwin", "freebsd", "dragonfly":
		// BSD stat: -f %B = birth time as seconds since epoch
		args = []string{"-f", "%B", path}
	default:
		return 0
	}

	out, err := exec.Command("stat", args...).Output()
	if err != nil {
		return 0
	}
	sec, err := strconv.ParseInt(strings.TrimSpace(string(out)), 10, 64)
	if err != nil || sec <= 0 {
		return 0
	}
	return sec
}

// getMtime returns the mtime of a file via os.Stat (platform-independent).
func getMtime(path string) int64 {
	info, err := os.Stat(path)
	if err != nil {
		return 0
	}
	return info.ModTime().Unix()
}

// findOldest probes all candidates and returns the oldest valid timestamp.
// Uses a single stat(1) call for birth times, then individual syscall.Stat for mtime.
func findOldest(paths []string) int64 {
	now := time.Now().Unix()
	var oldest int64

	update := func(ts int64) {
		if ts > linuxEpoch && ts <= now && (oldest == 0 || ts < oldest) {
			oldest = ts
		}
	}

	// Birth-time lookups via stat(1)
	for _, p := range paths {
		update(getBirthTime(p))
	}

	// Individual mtime lookups (pure syscall, no subprocess)
	for _, p := range paths {
		update(getMtime(p))
	}

	return oldest
}

// candidates returns OS-specific paths likely created at install time.
func candidates() []string {
	switch runtime.GOOS {
	case "linux":
		return []string{
			"/etc/machine-id",           // systemd — created at install
			"/etc/hostname",             // non-systemd fallback
			"/etc/localtime",            // almost universal
			"/var/log/installer",        // Debian/Ubuntu installer log dir
			"/var/log/installer/syslog", // Debian/Ubuntu installer syslog
			"/var/log/anaconda",         // Fedora/RHEL installer log dir
			"/",                         // root filesystem mount
		}
	case "darwin":
		return []string{
			"/var/db/.AppleSetupDone",
			"/var/db/receipts",
			"/private/var/db/.AppleSetupDone",
			"/System/Library/CoreServices/SystemVersion.plist",
		}
	case "freebsd", "dragonfly":
		return []string{
			"/entropy",
			"/etc/hostid",
			"/etc/rc.conf",
		}
	default:
		return nil
	}
}

// formatAge formats a duration into human-readable "X years, Y months, Z days" style.
func formatAge(d time.Duration, installDate time.Time) string {
	days := int(d.Hours() / 24)
	years := days / 365
	rem := days % 365
	months := rem / 30
	daysLeft := rem % 30

	dateFmt := installDate.Format("2006-01-02")

	plural := func(n int, word string) string {
		if n == 1 {
			return fmt.Sprintf("1 %s", word)
		}
		return fmt.Sprintf("%d %ss", n, word)
	}

	if years > 0 {
		if months > 0 {
			return fmt.Sprintf("%s, %s, %s (since %s)",
				plural(years, "year"), plural(months, "month"),
				plural(daysLeft, "day"), dateFmt)
		}
		return fmt.Sprintf("%s, %s (since %s)",
			plural(years, "year"), plural(daysLeft, "day"), dateFmt)
	}
	if months > 0 {
		return fmt.Sprintf("%s, %s (since %s)",
			plural(months, "month"), plural(daysLeft, "day"), dateFmt)
	}
	return fmt.Sprintf("%s (since %s)", plural(days, "day"), dateFmt)
}

func main() {
	paths := candidates()
	if paths == nil {
		fmt.Fprintf(os.Stderr, "Unsupported platform: %s\n", runtime.GOOS)
		os.Exit(1)
	}

	// Probe all candidates — oldest wins
	oldest := findOldest(paths)

	if oldest == 0 {
		fmt.Println("Unknown")
		os.Exit(1)
	}

	now := time.Now()
	installTime := time.Unix(oldest, 0)

	if installTime.After(now) {
		fmt.Println("Unknown")
		os.Exit(1)
	}

	fmt.Println(formatAge(now.Sub(installTime), installTime))
}
