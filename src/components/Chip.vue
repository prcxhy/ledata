<script setup lang="ts">
import { computed, useId } from 'vue';
import { DeviceData } from '../scripts/DeviceData';

const prop = defineProps<{
    name: string,
    chipIndex: number,
    devices: (DeviceData | null)[],
    status: boolean[],
    exclude: boolean[],
    filterMode: number,
    filterMax: number,
    filterMin: number,
}>();
const selectIndecies = defineModel<number[]>();

const emit = defineEmits(["exclude-toggle", "exclude-all"]);

function updateSelect(index: number) {
    let i = selectIndecies.value!.indexOf(index);
    if(i >= 0) {
        selectIndecies.value!.splice(i, 1);
    } else {
        selectIndecies.value!.push(index);
    }
    selectIndecies.value = selectIndecies.value!.sort((a, b) => a - b);
}

function selectAll() {
    let indecies: number[] = [];
    prop.status.forEach((exsist, index) => {
        if(exsist && !prop.exclude[index]) {
            indecies!.push(index);
        }
    });
    if(selectIndecies.value!.length >= indecies.length) {
        selectIndecies.value = [];
    } else {
        selectIndecies.value = indecies;
    }
}

function getMappingColor(mode: number, device: DeviceData) {
    let r = 255;
    if(mode == 0) {
        r = Math.round((device.max_lumi - prop.filterMin) / (prop.filterMax - prop.filterMin) * 223);
    }
    if(mode == 1) {
        // let a = (device.max_eqe - prop.filterMin) / (prop.filterMax - prop.filterMin);
        // let b = (Math.log10(a * 9.9 + 0.1) + 1) / 2;
        // r = Math.round(b * 223);
        r = Math.round((device.max_eqe - prop.filterMin) / (prop.filterMax - prop.filterMin) * 223);
    }
    if(mode == 2) {
        // let a = (device.valid_eqe - prop.filterMin) / (prop.filterMax - prop.filterMin);
        // let b = (Math.log10(a * 9.9 + 0.1) + 1) / 2;
        // r = Math.round(b * 223);
        r = Math.round((device.valid_eqe - prop.filterMin) / (prop.filterMax - prop.filterMin) * 223);
    }
    if(mode == 3) {
        r = Math.round((device.max_j - prop.filterMin) / (prop.filterMax - prop.filterMin) * 223);
    }
    if(mode == 4) {
        // let a = (device.leak_j - prop.filterMin) / (prop.filterMax - prop.filterMin);
        // let b = (Math.log10(a * 9.999 + 0.001) + 3) / 4;
        // r = Math.round(b * 223);
        // r = Math.round((Math.log10(device.leak_j) - prop.filterMin) / (prop.filterMax - prop.filterMin) * 223);
        r = Math.round(((device.leak_j ?? NaN) - prop.filterMin) / (prop.filterMax - prop.filterMin) * 223);
    }
    if(Number.isNaN(r)) {
        return 'rgb(255, 0, 255)'
    }
    return `rgb(${r + 32}, 0, 0)`
}

// 当前配色模式下没有数值的点：漏电流是空值的器件（第一个点亮度就大于 0，没有开压之前的点）
const noValue = computed(() => {
    return prop.devices.map(device => prop.filterMode == 4 && device?.leak_j === null)
})

const mappingColor = computed(() => {
    return prop.devices.map((device, index) => {
        if(device && !prop.exclude[index]) {
            return noValue.value[index]? 'rgb(144, 144, 144)': getMappingColor(prop.filterMode, device);
        } else if(!device) {
            return 'rgb(128, 128, 128)';
        } else {
            return 'darkcyan';
        }
    })
})

// ---------- 玻片图 ----------
// 图直接画在基片上：基片 2.5cm 见方记作 500，1mm = 20。
// 两条 ITO 位置固定；金属电极逐行成对，与 ITO 重叠处就是器件点，行数跟着点数走。
const ITO_X = [160, 300];
const ITO_WIDTH = 40;
// 同一页上有多个片子，渐变的 id 不能重名
const uid = useId();
const paint = (part: string) => `url(#${uid}-${part})`;

const layout = computed(() => {
    const count = prop.devices.length;
    // 每列 ceil(n/2) 个：左列排满，右列接着排
    const leftCount = Math.ceil(count / 2);
    const rows = Math.max(1, leftCount);
    // 行距最大 4mm（8 点时的原版图样）；行数多了在片名下方（5.5mm）到下方汇流电极之间均分，
    // 行数少时整组仍居中
    const pitch = Math.min(80, 320 / rows);
    // 器件点 = 电极 × ITO：宽随 ITO，高随电极
    const height = Math.min(40, pitch / 2);
    const top = Math.max(110, 250 - rows * pitch / 2 + (pitch - height) / 2);
    const round = (unit: number) => Number(unit.toFixed(4));
    const mm = (unit: number) => `${round(unit / 20)}mm`;
    const square = (column: number, row: number) => ({
        left: mm(ITO_X[column]),
        top: mm(top + row * pitch),
        width: mm(ITO_WIDTH),
        height: mm(height),
    });
    return {
        leftCount,
        electrodes: Array.from({ length: rows }, (_, row) => ({ y: round(top + row * pitch), height: round(height) })),
        slots: prop.devices.map((_, index) => square(index < leftCount ? 0 : 1, index < leftCount ? index : index - leftCount)),
        // 奇数个点：右列末位补一个空位，左右对称
        spacer: count % 2 == 1 ? square(1, rows - 1) : null,
        // 行距不足时标签字号跟着缩，免得上下标签叠在一起（8px 约需 3mm 行距）
        fontSize: Math.min(8, Math.floor(pitch * 0.15 * 2) / 2),
    };
});
</script>

<template>
    <div class="substrate" @click.left="selectAll" @click.right.prevent="$emit('exclude-all', prop.chipIndex)">
        <div v-for="(device, index) in prop.devices" :key="index" :class="['device',
            index < layout.leftCount ? 'device-left': 'device-right',
            (prop.status[index] && selectIndecies!.includes(index))? 'device-active': '',
            prop.exclude[index]? 'device-exclude': '',
        ]"
        :style="{ ...layout.slots[index], backgroundColor: mappingColor[index] }"
        @click.left.stop="() => {
            if(prop.status[index]) {
                updateSelect(index)
            }
        }"
        @click.right.stop.prevent="$emit('exclude-toggle', [prop.chipIndex, index])">
            <p class="device-label" :style="{ fontSize: `${layout.fontSize}px` }">{{ prop.status[index]? device?.name.split('@')[0]: "空" }}</p>
            <span v-if="noValue[index]" class="device-na" title="漏电流为空：这个器件没有开压之前的点">—</span>
        </div>
        <div v-if="layout.spacer" class="device device-right device-spacer" :style="layout.spacer">
            <p class="device-label" :style="{ fontSize: `${layout.fontSize}px` }">空</p>
        </div>
        <svg class="wafer" viewBox="0 0 500 500">
            <defs>
                <linearGradient :id="`${uid}-base`" x1="250" y1="500" x2="250" y2="0" gradientUnits="userSpaceOnUse">
                    <stop offset="0" stop-color="#fff" stop-opacity="0"/>
                    <stop offset=".17" stop-color="#7cb297" stop-opacity=".05"/>
                    <stop offset=".5" stop-color="#006934" stop-opacity=".1"/>
                    <stop offset=".83" stop-color="#7cb297" stop-opacity=".05"/>
                    <stop offset="1" stop-color="#fff" stop-opacity="0"/>
                </linearGradient>
                <linearGradient :id="`${uid}-ito`" x1="180" y1="500" x2="180" y2="0" gradientUnits="userSpaceOnUse">
                    <stop offset="0" stop-color="#601986" stop-opacity=".1"/>
                    <stop offset=".28" stop-color="#854fa2" stop-opacity=".08"/>
                    <stop offset=".5" stop-color="#fcfbfd" stop-opacity="0"/>
                    <stop offset=".5" stop-color="#fff" stop-opacity="0"/>
                    <stop offset=".52" stop-color="#f4e6f2" stop-opacity="0"/>
                    <stop offset=".73" stop-color="#a93d9e" stop-opacity=".08"/>
                    <stop offset="1" stop-color="#920783" stop-opacity=".1"/>
                </linearGradient>
                <!-- 电极：靠着基片左右边缘的一侧灰，往中间渐白 -->
                <linearGradient :id="`${uid}-electrode-left`" x1="0" y1="0" x2="200" y2="0" gradientUnits="userSpaceOnUse">
                    <stop offset="0" stop-color="#dcdddd"/>
                    <stop offset=".33" stop-color="#e1e1e1"/>
                    <stop offset=".72" stop-color="#eff0f0"/>
                    <stop offset="1" stop-color="#fff"/>
                </linearGradient>
                <linearGradient :id="`${uid}-electrode-right`" x1="300" y1="0" x2="500" y2="0" gradientUnits="userSpaceOnUse">
                    <stop offset="0" stop-color="#fff"/>
                    <stop offset=".28" stop-color="#eff0f0"/>
                    <stop offset=".67" stop-color="#e1e1e1"/>
                    <stop offset="1" stop-color="#dcdddd"/>
                </linearGradient>
                <linearGradient :id="`${uid}-bus`" x1="150" y1="0" x2="350" y2="0" gradientUnits="userSpaceOnUse">
                    <stop offset="0" stop-color="#f7f8f8"/>
                    <stop offset=".19" stop-color="#f1f2f2"/>
                    <stop offset=".42" stop-color="#e3e4e4"/>
                    <stop offset=".5" stop-color="#dcdddd"/>
                    <stop offset=".58" stop-color="#e3e4e4"/>
                    <stop offset=".81" stop-color="#f1f2f2"/>
                    <stop offset="1" stop-color="#f7f8f8"/>
                </linearGradient>
            </defs>
            <rect :fill="paint('base')" x="0" y="0" width="500" height="500" opacity=".5" stroke="#006934" stroke-miterlimit="10" stroke-width="4"/>
            <rect :fill="paint('ito')" x="160" y="0" width="40" height="500"/>
            <rect :fill="paint('ito')" x="300" y="0" width="40" height="500"/>
            <template v-for="electrode in layout.electrodes" :key="electrode.y">
                <rect :fill="paint('electrode-left')" x="0" :y="electrode.y" width="200" :height="electrode.height"/>
                <rect :fill="paint('electrode-right')" x="300" :y="electrode.y" width="200" :height="electrode.height"/>
            </template>
            <rect :fill="paint('bus')" x="150" y="20" width="200" height="40"/>
            <rect :fill="paint('bus')" x="150" y="440" width="200" height="40"/>
        </svg>
        <p class="chip-name">{{ prop.name }}</p>
    </div>
</template>
