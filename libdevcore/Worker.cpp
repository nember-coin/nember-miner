/*
    This file is part of kawpowminer.

    kawpowminer is free software: you can redistribute it and/or modify
    it under the terms of the GNU General Public License as published by
    the Free Software Foundation, either version 3 of the License, or
    (at your option) any later version.

    kawpowminer is distributed in the hope that it will be useful,
    but WITHOUT ANY WARRANTY; without even the implied warranty of
    MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
    GNU General Public License for more details.

    You should have received a copy of the GNU General Public License
    along with kawpowminer.  If not, see <http://www.gnu.org/licenses/>.
*/
/** @file Worker.cpp
 * @author Gav Wood <i@gavwood.com>
 * @date 2014
 */

#include <chrono>
#include <thread>

#include "Log.h"
#include "Worker.h"

using namespace std;
using namespace dev;

std::atomic<bool> g_workerFailed{false};

void Worker::startWorking()
{
    //	cnote << "startWorking for thread" << m_name;
    Guard l(x_work);
    if (m_work)
    {
        WorkerState ex = WorkerState::Stopped;
        m_state.compare_exchange_weak(ex, WorkerState::Starting, std::memory_order_relaxed);
    }
    else
    {
        m_state = WorkerState::Starting;
        m_work.reset(new thread([&]() {
            setThreadName(m_name.c_str());
            unsigned failures = 0;
            while (m_state != WorkerState::Killing)
            {
                WorkerState ex = WorkerState::Starting;
                m_state.compare_exchange_strong(ex, WorkerState::Started);

                bool failed = false;
                const auto started = chrono::steady_clock::now();
                try
                {
                    workLoop();
                }
                catch (std::exception const& _e)
                {
                    failed = true;
                    clog(WarnChannel) << "Mining stopped on this device: " << _e.what();
                }

                // A driver restart or an unstable overclock can pass, so try again after a
                // pause instead of leaving the device idle until someone notices.
                if (failed && m_state == WorkerState::Started)
                {
                    if (chrono::steady_clock::now() - started > chrono::minutes(10))
                        failures = 0;
                    failures++;
                    if (g_exitOnError || (failures > 3 && exitWhenBroken()))
                    {
                        clog(WarnChannel) << (g_exitOnError ? "Terminating due to --exit" :
                                                              "The device does not recover. "
                                                              "Terminating, please restart.");
                        g_workerFailed = true;
                        raise(SIGTERM);
                    }
                    else
                    {
                        const auto pause = chrono::seconds(failures > 3 ? 300 : 10 * failures);
                        clog(WarnChannel) << "Trying again in " << pause.count() << " seconds";
                        const auto until = chrono::steady_clock::now() + pause;
                        while (m_state == WorkerState::Started &&
                               chrono::steady_clock::now() < until)
                            this_thread::sleep_for(chrono::milliseconds(100));
                        if (m_state == WorkerState::Started)
                            continue;
                    }
                }

                ex = m_state.exchange(WorkerState::Stopped);
                if (ex == WorkerState::Killing || ex == WorkerState::Starting)
                    m_state.exchange(ex);

                while (m_state == WorkerState::Stopped)
                    this_thread::sleep_for(chrono::milliseconds(20));
            }
        }));
        //		cnote << "Spawning" << m_name;
    }
    while (m_state == WorkerState::Starting)
        this_thread::sleep_for(chrono::microseconds(20));
}

void Worker::triggerStopWorking()
{
    DEV_GUARDED(x_work)
    if (m_work)
    {
        WorkerState ex = WorkerState::Started;
        m_state.compare_exchange_weak(ex, WorkerState::Stopping, std::memory_order_relaxed);
    }
}

void Worker::stopWorking()
{
    DEV_GUARDED(x_work)
    if (m_work)
    {
        WorkerState ex = WorkerState::Started;
        m_state.compare_exchange_weak(ex, WorkerState::Stopping, std::memory_order_relaxed);

        while (m_state != WorkerState::Stopped)
            this_thread::sleep_for(chrono::microseconds(20));
    }
}

Worker::~Worker()
{
    DEV_GUARDED(x_work)
    if (m_work)
    {
        m_state.exchange(WorkerState::Killing);
        m_work->join();
        m_work.reset();
    }
}
