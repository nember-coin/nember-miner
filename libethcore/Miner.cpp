/*
 This file is part of ethereum.

 kawpowminer is free software: you can redistribute it and/or modify
 it under the terms of the GNU General Public License as published by
 the Free Software Foundation, either version 3 of the License, or
 (at your option) any later version.

 ethereum is distributed in the hope that it will be useful,
 but WITHOUT ANY WARRANTY; without even the implied warranty of
 MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 GNU General Public License for more details.

 You should have received a copy of the GNU General Public License
 along with kawpowminer.  If not, see <http://www.gnu.org/licenses/>.
 */

#include "Miner.h"

namespace dev
{
namespace eth
{

unsigned Miner::s_dagLoadMode = 0;
unsigned Miner::s_dagLoadIndex = 0;
unsigned Miner::s_minersCount = 0;

FarmFace* FarmFace::m_this = nullptr;

DeviceDescriptor Miner::getDescriptor()
{
    return m_deviceDescriptor;
}

void Miner::setWork(WorkPackage const& _work)
{
    {

        boost::mutex::scoped_lock l(x_work);

        // Kept while paused too, so the miner can go on at once when it resumes (see work())
        m_work = _work;

#ifdef DEV_BUILD
        m_workSwitchStart = std::chrono::steady_clock::now();
#endif
    }

    kick_miner();
}

void Miner::pause(MinerPauseEnum what) 
{
    {
        boost::mutex::scoped_lock l(x_pause);
        m_pauseFlags.set(what);
    }
    if (what == MinerPauseEnum::PauseDueToFarmPaused)
    {
        // The connection is gone and its job with it
        boost::mutex::scoped_lock l(x_work);
        m_work.header = h256();
    }
    kick_miner();
}

bool Miner::paused()
{
    boost::mutex::scoped_lock l(x_pause);
    return m_pauseFlags.any();
}

bool Miner::pauseTest(MinerPauseEnum what)
{
    boost::mutex::scoped_lock l(x_pause);
    return m_pauseFlags.test(what);
}

std::string Miner::pausedString()
{
    boost::mutex::scoped_lock l(x_pause);
    std::string retVar;
    if (m_pauseFlags.any())
    {
        for (int i = 0; i < MinerPauseEnum::Pause_MAX; i++)
        {
            if (m_pauseFlags[(MinerPauseEnum)i])
            {
                if (!retVar.empty())
                    retVar.append("; ");

                if (i == MinerPauseEnum::PauseDueToOverHeating)
                    retVar.append("Overheating");
                else if (i == MinerPauseEnum::PauseDueToAPIRequest)
                    retVar.append("Api request");
                else if (i == MinerPauseEnum::PauseDueToFarmPaused)
                    retVar.append("Farm suspended");
                else if (i == MinerPauseEnum::PauseDueToInsufficientMemory)
                    retVar.append("Insufficient GPU memory");
                else if (i == MinerPauseEnum::PauseDueToInitEpochError)
                    retVar.append("Epoch initialization error");

            }
        }
    }
    return retVar;
}

void Miner::resume(MinerPauseEnum fromwhat) 
{
    {
        boost::mutex::scoped_lock l(x_pause);
        if (!m_pauseFlags.test(fromwhat))
            return;
        m_pauseFlags.reset(fromwhat);
    }
    kick_miner();
}

float Miner::RetrieveHashRate() noexcept
{
    return m_hashRate.load(std::memory_order_relaxed);
}

void Miner::TriggerHashRateUpdate() noexcept
{
    bool b = false;
    if (m_hashRateUpdate.compare_exchange_weak(b, true, std::memory_order_relaxed))
        return;
    // GPU didn't respond to last trigger, assume it's dead.
    // This can happen on CUDA if:
    //   runtime of --cuda-grid-size * --cuda-streams exceeds time of m_collectInterval
    m_hashRate = 0.0;
}

bool Miner::initEpoch()
{
    // When loading of DAG is sequential wait for
    // this instance to become current
    if (s_dagLoadMode == DAG_LOAD_MODE_SEQUENTIAL)
    {
        // A device that failed or is paused never takes its turn, so do not wait forever
        const auto until = std::chrono::steady_clock::now() + std::chrono::minutes(3);
        while (s_dagLoadIndex < m_index && !shouldStop() &&
               std::chrono::steady_clock::now() < until)
        {
            boost::system_time const timeout =
                boost::get_system_time() + boost::posix_time::seconds(3);
            boost::mutex::scoped_lock l(x_work);
            m_dag_loaded_signal.timed_wait(l, timeout);
        }
        if (shouldStop())
            return false;
    }

    // Run the internal initialization
    // specific for miner
    bool result = initEpoch_internal();
    m_lastEpochInit = std::chrono::steady_clock::now();

    // Advance to next miner or reset to zero for 
    // next run if all have processed
    if (s_dagLoadMode == DAG_LOAD_MODE_SEQUENTIAL)
    {
        s_dagLoadIndex = (m_index + 1);
        if (s_minersCount == s_dagLoadIndex)
            s_dagLoadIndex = 0;
        else
            m_dag_loaded_signal.notify_all();
    }

    return result;
}

WorkPackage Miner::work() const
{
    {
        boost::mutex::scoped_lock l(x_pause);
        if (m_pauseFlags.any())
            return WorkPackage();
    }
    boost::mutex::scoped_lock l(x_work);
    return m_work;
}

void Miner::updateHashRate(uint32_t _groupSize, uint32_t _increment) noexcept
{
    m_groupCount += _increment;
    bool b = true;
    if (!m_hashRateUpdate.compare_exchange_weak(b, false, std::memory_order_relaxed))
        return;
    using namespace std::chrono;
    auto t = steady_clock::now();
    auto us = duration_cast<microseconds>(t - m_hashTime).count();
    m_hashTime = t;

    m_hashRate.store(
        us ? (float(m_groupCount * _groupSize) * 1.0e6f) / us : 0.0f, std::memory_order_relaxed);
    m_groupCount = 0;
}

void Miner::gpuLoadSleep(
    std::chrono::steady_clock::duration _busy, const std::function<bool()>& _wake)
{
    using namespace std::chrono;
    const unsigned load = FarmFace::f().get_gpu_load();
    if (load >= 100 || load == 0 || _busy <= steady_clock::duration::zero())
        return;

    // Idle time owed for the GPU work done so far. A round is often only a few
    // ms while sleeps are much coarser (about 15.6 ms on Windows), so idle time
    // is collected and slept in one go once it reaches 100 ms, and what was
    // really slept is paid back (oversleeping carries over to the next rounds).
    // Capped below the farm's 5 s hashrate collect interval (a miner silent
    // for longer is shown as dead).
    m_gpuLoadDebt += duration_cast<microseconds>(_busy) * (100 - load) / load;
    m_gpuLoadDebt = std::min(m_gpuLoadDebt, microseconds(seconds(4)));
    if (m_gpuLoadDebt < milliseconds(100))
        return;

    const auto start = steady_clock::now();
    const auto until = start + m_gpuLoadDebt;
    const auto chunk = milliseconds(50);
    while (!_wake())
    {
        auto now = steady_clock::now();
        if (now >= until)
            break;
        auto left = until - now;
        std::this_thread::sleep_for(left < chunk ? left : steady_clock::duration(chunk));
    }
    m_gpuLoadDebt -= duration_cast<microseconds>(steady_clock::now() - start);
    m_gpuLoadDebt = std::max(m_gpuLoadDebt, -microseconds(seconds(1)));
}

void Miner::startCompile(std::function<void()> _compile)
{
    joinCompile();
    m_compileThread.reset(new boost::thread([this, _compile]() {
        setThreadName(name().c_str());
        dropThreadPriority();
        try
        {
            _compile();
        }
        catch (...)
        {
            m_compileError = std::current_exception();
        }
    }));
}

void Miner::joinCompile(bool _quiet)
{
    if (m_compileThread)
    {
        m_compileThread->join();
        m_compileThread.reset();
    }
    std::exception_ptr error;
    std::swap(error, m_compileError);
    if (error && !_quiet)
        std::rethrow_exception(error);
}

bool Miner::epochRetryDue()
{
    return (pauseTest(MinerPauseEnum::PauseDueToInsufficientMemory) ||
               pauseTest(MinerPauseEnum::PauseDueToInitEpochError)) &&
           std::chrono::steady_clock::now() - m_lastEpochInit > std::chrono::seconds(30);
}

bool Miner::dropThreadPriority()
{
#if defined(__linux__)
    // Non Posix hack to lower compile thread's priority. Under POSIX
    // the nice value is a process attribute, under Linux it's a thread
    // attribute
    return nice(5) != -1;
#elif defined(WIN32)
    return SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
#else
    return false;
#endif
}


}  // namespace eth
}  // namespace dev
