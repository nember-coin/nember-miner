// Nember miner: background check for a newer release.
// Copyright (c) 2026 Nember developers. GPL-3.0, like the rest of the miner.
//
// Reads a small JSON file over HTTPS, for example
//   {"latest":"1.2.7","url":"https://github.com/nember-coin/nember-miner/releases"}
// and prints a notice when "latest" is newer than this build. It never
// downloads or runs anything, never blocks mining, and stays silent when the
// file cannot be read. Disabled with --no-update-check.

#pragma once

#include <string>

#define NEMBER_UPDATE_URL_TEXT "https://nember.org/miner-version.json"

namespace dev
{
namespace eth
{
class UpdateCheck
{
public:
    /// Starts the background thread: first check shortly after start, then every 24 h.
    static void start();

    /// Stops the thread (aborts a request in flight).
    static void stop();

    /// True if version _a is greater than _b. Compares the dot separated numbers
    /// ("1.2.10" > "1.2.9"); anything after '-' or '+' is ignored.
    static bool isNewer(const std::string& _a, const std::string& _b);
};

}  // namespace eth
}  // namespace dev
