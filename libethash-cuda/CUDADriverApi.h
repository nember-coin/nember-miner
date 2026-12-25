/*
This file is part of kawpowminer.

kawpowminer is free software: you can redistribute it and/or modify
it under the terms of the GNU General Public License as published by
the Free Software Foundation, either version 3 of the License, or
(at your option) any later version.

Copyright (c) 2026 Nember developers
*/

// Nember: the miner does not link the CUDA driver library (nvcuda.dll on
// Windows, libcuda.so.1 on Linux). The few driver functions it uses are
// fetched through the CUDA runtime the first time an NVIDIA card is used, so
// the same package also starts on computers that have only AMD cards.

#pragma once

#include <cuda.h>

struct CUDADriverApi
{
    decltype(&::cuGetErrorName) cuGetErrorName = nullptr;
    decltype(&::cuDeviceGet) cuDeviceGet = nullptr;
    decltype(&::cuDevicePrimaryCtxRelease) cuDevicePrimaryCtxRelease = nullptr;
    decltype(&::cuDevicePrimaryCtxSetFlags) cuDevicePrimaryCtxSetFlags = nullptr;
    decltype(&::cuDevicePrimaryCtxRetain) cuDevicePrimaryCtxRetain = nullptr;
    decltype(&::cuCtxSetCurrent) cuCtxSetCurrent = nullptr;
    decltype(&::cuModuleLoadDataEx) cuModuleLoadDataEx = nullptr;
    decltype(&::cuModuleUnload) cuModuleUnload = nullptr;
    decltype(&::cuModuleGetFunction) cuModuleGetFunction = nullptr;
    decltype(&::cuLaunchKernel) cuLaunchKernel = nullptr;
};

// The driver functions, loaded on the first call. Throws cuda_runtime_error
// if the NVIDIA driver or one of the functions is missing.
const CUDADriverApi& cuDriver();
