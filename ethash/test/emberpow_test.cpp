// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license.
//
// Checks that the miner's EmberPow library gives exactly the same results as
// the Nember node: the same seed chain, the same fixed DAG size and the same
// 17 ProgPoW hashes (test vectors copied from the node). Exit code 0 = all match.

#include <ethash/ethash.hpp>
#include <ethash/keccak.hpp>
#include <ethash/progpow.hpp>

#include <cstdio>
#include <cstring>
#include <string>

#include "progpow_test_vectors.hpp"

namespace
{
int failures = 0;

std::string hex(const ethash::hash256& h)
{
    static const char* d = "0123456789abcdef";
    std::string s;
    for (auto b : h.bytes)
    {
        s.push_back(d[b >> 4]);
        s.push_back(d[b & 0xf]);
    }
    return s;
}

ethash::hash256 unhex(const char* s)
{
    ethash::hash256 h{};
    for (int i = 0; i < 32; ++i)
    {
        unsigned v = 0;
        std::sscanf(s + 2 * i, "%2x", &v);
        h.bytes[i] = static_cast<uint8_t>(v);
    }
    return h;
}

void check(bool ok, const std::string& what)
{
    std::printf("%s  %s\n", ok ? "ok  " : "FAIL", what.c_str());
    if (!ok)
        ++failures;
}
}  // namespace

int main()
{
    // Seed chain starts at keccak256("Nember").
    const auto seed0 = ethash::calculate_epoch_seed(0);
    const auto seed1 = ethash::calculate_epoch_seed(1);
    check(hex(seed0) == "365192176ad66433db1f0fb78263a0546db6647a964ba5c7b15d702c35fa7695",
        "epoch 0 seed = keccak256(\"Nember\")");
    check(hex(ethash::keccak256(reinterpret_cast<const uint8_t*>("Nember"), 6)) == hex(seed0),
        "keccak256(\"Nember\") computed directly");
    check(hex(seed1) == "94b52135dac97de9b614621d48ecdfd40078eba5070bf40e5b6b3230c194720e",
        "epoch 1 seed");
    check(hex(ethash::calculate_epoch_seed(2)) == hex(ethash::keccak256(seed1)), "epoch 2 seed");

    // Seed -> epoch lookup, including epochs far in the future.
    for (int e : {0, 1, 2, 1401, 29999})
        check(ethash::find_epoch_number(ethash::calculate_epoch_seed(e)) == e,
            "find_epoch_number(seed(" + std::to_string(e) + "))");
    // A Ravencoin epoch 0 seed (32 zero bytes) is not a Nember seed.
    check(ethash::find_epoch_number(ethash::hash256{}) == -1, "Ravencoin zero seed is not found");

    // DAG and light cache never grow: 2.5 GiB and 40 MiB at every epoch.
    for (int e : {0, 1, 192, 1401, 30000})
    {
        const auto e_s = std::to_string(e);
        check(ethash::calculate_full_dataset_num_items(e) == 20971507,
            "full dataset items at epoch " + e_s);
        check(ethash::calculate_light_cache_num_items(e) == 655357,
            "light cache items at epoch " + e_s);
    }
    check(ethash::get_full_dataset_size(20971507) == 2684352896ULL, "full dataset bytes");
    check(ethash::get_light_cache_size(655357) == 41942848, "light cache bytes");

    // ProgPoW hashes: must match the node bit for bit.
    ethash::epoch_context_ptr ctx{nullptr, nullptr};
    int n = 0;
    for (const auto& t : progpow_hash_test_cases)
    {
        const int epoch = ethash::get_epoch_number(t.block_number);
        if (!ctx || ctx->epoch_number != epoch)
            ctx = ethash::create_epoch_context(epoch);
        const auto header = unhex(t.header_hash_hex);
        const uint64_t nonce = std::stoull(t.nonce_hex, nullptr, 16);
        const auto r = progpow::hash(*ctx, t.block_number, header, nonce);
        const auto name = "vector " + std::to_string(++n) + " (block " +
                          std::to_string(t.block_number) + ")";
        check(hex(r.mix_hash) == t.mix_hash_hex && hex(r.final_hash) == t.final_hash_hex, name);
        check(progpow::verify(*ctx, t.block_number, header, unhex(t.mix_hash_hex), nonce,
                  unhex(t.final_hash_hex)),
            name + " verify");
    }
    check(n == 17, "17 vectors");

    std::printf("%s: %d failure(s)\n", failures ? "FAILED" : "PASSED", failures);
    return failures ? 1 : 0;
}
