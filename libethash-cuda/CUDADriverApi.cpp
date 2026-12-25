/*
This file is part of kawpowminer.

kawpowminer is free software: you can redistribute it and/or modify
it under the terms of the GNU General Public License as published by
the Free Software Foundation, either version 3 of the License, or
(at your option) any later version.

Copyright (c) 2026 Nember developers
*/

#include <mutex>
#include <string>

#include <cuda_runtime.h>

#include "CUDADriverApi.h"
#include "CUDAMiner_cuda.h"

namespace
{
CUDADriverApi g_api;
std::once_flag g_once;
std::string g_error;

template <typename Fn>
void load(Fn& fn, const char* name)
{
    void* ptr = nullptr;
    cudaDriverEntryPointQueryResult status = cudaDriverEntryPointSymbolNotFound;
    cudaError_t err = cudaGetDriverEntryPoint(name, &ptr, cudaEnableDefault, &status);
    if (err != cudaSuccess || status != cudaDriverEntryPointSuccess || ptr == nullptr)
    {
        if (g_error.empty())
            g_error = std::string("CUDA driver function ") + name + " not available (" +
                      cudaGetErrorString(err) + ")";
        return;
    }
    fn = reinterpret_cast<Fn>(ptr);
}

// #f gives the plain name ("cuDevicePrimaryCtxRelease"); the runtime then
// returns the version that matches the CUDA headers, like the _v2 the header
// macros select.
#define NEMBER_LOAD_CU(f) load(g_api.f, #f)

void loadAll()
{
    NEMBER_LOAD_CU(cuGetErrorName);
    NEMBER_LOAD_CU(cuDeviceGet);
    NEMBER_LOAD_CU(cuDevicePrimaryCtxRelease);
    NEMBER_LOAD_CU(cuDevicePrimaryCtxSetFlags);
    NEMBER_LOAD_CU(cuDevicePrimaryCtxRetain);
    NEMBER_LOAD_CU(cuCtxSetCurrent);
    NEMBER_LOAD_CU(cuModuleLoadDataEx);
    NEMBER_LOAD_CU(cuModuleUnload);
    NEMBER_LOAD_CU(cuModuleGetFunction);
    NEMBER_LOAD_CU(cuLaunchKernel);
}
}  // namespace

const CUDADriverApi& cuDriver()
{
    std::call_once(g_once, loadAll);
    if (!g_error.empty())
        throw cuda_runtime_error(g_error);
    return g_api;
}
