/* HYWOS 协作调度器（C 实现）
 *
 * UEFI 阶段没有 APIC 定时器，桌面采用协作式调度：UI 每帧让出 CPU，
 * 内核按优先级轮转任务并记录上下文切换次数。任务表由内核持有。
 */
#include "hyw_kernel.h"

typedef struct {
    char name[24];
    int state;
    int used;
    unsigned int prio;
    unsigned long long switches;
} HywTask;

static HywTask gTasks[HYW_MAX_TASKS];
static unsigned int gTaskCount = 0;
static unsigned int gCursor = 0;
static unsigned int gSwitches = 0;

static void copy_str(char *dst, unsigned int cap, const char *src) {
    unsigned int i = 0;
    if (dst == 0 || cap == 0) {
        return;
    }
    if (src == 0) {
        dst[0] = 0;
        return;
    }
    while (src[i] != 0 && i + 1 < cap) {
        dst[i] = src[i];
        i++;
    }
    dst[i] = 0;
}

void hyw_sched_init(void) {
    unsigned int i;
    for (i = 0; i < HYW_MAX_TASKS; i++) {
        gTasks[i].name[0] = 0;
        gTasks[i].state = HYW_TASK_UNUSED;
        gTasks[i].used = 0;
        gTasks[i].prio = 0;
        gTasks[i].switches = 0;
    }
    gTaskCount = 0;
    gCursor = 0;
    gSwitches = 0;
}

int hyw_task_register(const char *name, unsigned int prio) {
    unsigned int i;
    if (gTaskCount >= HYW_MAX_TASKS) {
        return -1;
    }
    for (i = 0; i < HYW_MAX_TASKS; i++) {
        if (!gTasks[i].used) {
            gTasks[i].used = 1;
            gTasks[i].state = HYW_TASK_READY;
            gTasks[i].prio = prio;
            gTasks[i].switches = 0;
            copy_str(gTasks[i].name, sizeof(gTasks[i].name), name);
            gTaskCount++;
            return (int)i;
        }
    }
    return -1;
}

void hyw_task_set_state(int id, int state) {
    if (id < 0 || id >= HYW_MAX_TASKS || !gTasks[id].used) {
        return;
    }
    if (state < HYW_TASK_READY || state > HYW_TASK_BLOCKED) {
        state = HYW_TASK_READY;
    }
    gTasks[id].state = state;
}

int hyw_task_yield(void) {
    unsigned int i;
    int picked = -1;
    unsigned int best = 0;
    if (gTaskCount == 0) {
        return -1;
    }
    for (i = 0; i < HYW_MAX_TASKS; i++) {
        unsigned int idx = (gCursor + i) % HYW_MAX_TASKS;
        if (gTasks[idx].used && gTasks[idx].state != HYW_TASK_BLOCKED) {
            if (picked < 0 || gTasks[idx].prio > best) {
                picked = (int)idx;
                best = gTasks[idx].prio;
            }
        }
    }
    if (picked < 0) {
        return -1;
    }
    for (i = 0; i < HYW_MAX_TASKS; i++) {
        if (gTasks[i].used && gTasks[i].state == HYW_TASK_RUNNING) {
            gTasks[i].state = HYW_TASK_READY;
        }
    }
    gTasks[picked].state = HYW_TASK_RUNNING;
    gTasks[picked].switches++;
    gCursor = ((unsigned int)picked + 1) % HYW_MAX_TASKS;
    gSwitches++;
    return picked;
}

unsigned int hyw_task_count(void) {
    return gTaskCount;
}

unsigned int hyw_task_switches(void) {
    return gSwitches;
}

const char *hyw_task_name(unsigned int index) {
    if (index >= HYW_MAX_TASKS || !gTasks[index].used) {
        return "";
    }
    return gTasks[index].name;
}

int hyw_task_state(unsigned int index) {
    if (index >= HYW_MAX_TASKS || !gTasks[index].used) {
        return HYW_TASK_UNUSED;
    }
    return gTasks[index].state;
}

unsigned int hyw_task_prio(unsigned int index) {
    if (index >= HYW_MAX_TASKS || !gTasks[index].used) {
        return 0;
    }
    return gTasks[index].prio;
}

unsigned long long hyw_task_switch_of(unsigned int index) {
    if (index >= HYW_MAX_TASKS || !gTasks[index].used) {
        return 0;
    }
    return gTasks[index].switches;
}