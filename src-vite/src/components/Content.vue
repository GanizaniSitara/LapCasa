<template>

  <div
    ref="contentRootRef"
    tabindex="-1"
    class="relative flex-1 flex flex-col select-none outline-none"
    :style="{ '--lap-bottom-chrome': bottomChrome + 'px' }"
    @focus="activateContentPane"
    @mousedown.capture="activateContentPane"
    @mouseenter="isContentHovered = true"
    @mouseleave="isContentHovered = false"
    @wheel.capture="handleContentWheel"
    @keydown="handleLocalKeyDown"
    @dragover.prevent
  >

    <!-- Loading overlay -->
    <transition name="fade">
      <div v-if="isProcessing" class="absolute inset-0 bg-base-100/50 flex items-center justify-center z-50 rounded-box">
        <span class="loading loading-dots text-primary"></span>
      </div>
    </transition>

    <!-- title bar -->
    <div
      v-if="!showWelcomeContent"
      class="absolute top-0 left-0 right-0 px-2 h-12 flex flex-row flex-nowrap items-center justify-between bg-base-300 z-30 overflow-hidden"
      data-tauri-drag-region
    >
      <!-- title -->
      <div class="mr-1 flex flex-row items-center gap-1 min-w-0 flex-1 overflow-hidden" data-tauri-drag-region>
        <TButton v-if="tempViewMode !== 'none'"
          :icon="IconPrev"
          :buttonSize="'medium'"
          :tooltip="$t('toolbar.tooltip.back')"
          :selected="true"
          @click="exitTempViewMode"
        />
        <component v-if="currentTitleIcon" 
          :is="currentTitleIcon" 
          class="t-icon-size-sm shrink-0"
          :class="{ 'cursor-pointer text-primary': tempViewMode !== 'none' }" 
          @click="handleTitleClick"
        />
        <Breadcrumb
          v-if="contentTitle"
          :items="titleBreadcrumbItems"
          :highlight="tempViewMode !== 'none'"
          size="large"
          class="min-w-0 overflow-hidden"
          @navigate="handleTitleBreadcrumbNavigate"
        />
        <span v-if="isPersonView && personFaces.ignoredMode" class="ml-3 text-sm text-base-content/70 whitespace-nowrap truncate">
          Ignored faces. Press tick if it is this person after all.
        </span>
        <span v-else-if="isPersonView && personSuggestionCount > 0" class="ml-3 text-sm text-base-content/70 whitespace-nowrap truncate">
          Press tick to confirm match, press "x" to ignore.
        </span>
      </div>

      <!-- toolbar -->
      <div class="flex items-center gap-2 shrink-0">

        <!-- file type options -->
        <DropDownSelect
          :icon="IconFilter"
          :options="fileTypeOptions"
          :multiSelect="true"
          :selectedValues="fileTypeSelectedValues"
          :summaryLabel="fileTypeSummaryLabel"
          :separatorsAfter="[0]"
          :disabled="isFixedAiResultView || tempViewMode === 'album' || isScanStreamingMode"
          :selected="activeFileTypeMask !== 0"
          @multi-select="handleFileTypeSelect"
        />

        <!-- sort type options -->
        <DropDownSelect
          :icon="isRandomSort ? IconSortingShuffle : (config.search.sortOrder === 0 ? IconSortingAsc : IconSortingDesc)"
          :options="toolbarSortOptions"
          :defaultIndex="toolbarSortType"
          :extendOptions="toolbarSortExtendOptions"
          :defaultExtendIndex="toolbarSortOrder"
          :extendDisabled="isRandomSort"
          :disabled="isSortControlDisabled"
          :selected="isSmartAlbumSortOverride"
          @select="handleSortTypeSelect"
        />

        <!-- global grouping options for query-backed grid views -->
        <DropDownSelect
          :icon="IconGroup"
          :options="toolbarGroupOptions"
          :defaultIndex="toolbarGroupIndex"
          :separatorsAfter="toolbarGroupOptions.length > 1 ? [0] : []"
          :disabled="isGroupControlDisabled"
          :selected="isSmartAlbumGroupOverride"
          @select="handleGroupSelect"
        />

        <!-- select and layout section -->
        <div class="flex flex-row items-center">
          <IconSeparator class="t-icon-size text-base-content/15" />

          <!-- person view: show faces or whole pictures (Picasa toggle) -->
          <template v-if="isPersonView">
            <!-- Picasa suggestions: the button opens the review (tick / x per face).
                 In the People view each person's header carries these, so not here. -->
            <template v-if="personSuggestionCount > 0 && !isPeopleAllView">
              <button
                type="button"
                class="btn btn-xs h-7 px-1.5 gap-1 border"
                :class="personFaces.reviewMode ? 'bg-orange-500/15 border-orange-500/60 text-orange-600' : 'btn-ghost border-base-content/15 text-base-content/80'"
                :title="personFaces.reviewMode ? 'Back to confirmed photos' : 'Review suggested matches'"
                data-testid="person-suggestion-count"
                @click="personFaces.ignoredMode = false; personFaces.reviewMode = !personFaces.reviewMode"
              >
                <IconPerson class="w-4 h-4" />
                <span class="inline-flex w-3.5 h-3.5 items-center justify-center rounded-full bg-orange-500 text-white text-[10px] font-bold leading-none">?</span>
                <span class="text-xs whitespace-nowrap">{{ personSuggestionCount.toLocaleString() }} {{ personSuggestionCount === 1 ? 'suggestion' : 'suggestions' }}</span>
              </button>
              <button class="btn btn-xs h-7 ml-1 btn-ghost" title="Ignore every suggested face for this person" @click="promptIgnoreAll()">Ignore all</button>
              <IconSeparator class="t-icon-size text-base-content/15" />
            </template>
            <!-- LAP-006: shown once a date order is chosen (People header menu); a click cycles it -->
            <button
              v-if="Number(config.settings.personFaceSort || 0) > 0"
              type="button"
              class="btn btn-xs h-7 mr-1 border border-base-content/15 btn-ghost text-base-content/80"
              data-person-face-sort
              title="Order of this person's photos - click for the next order"
              @click="cyclePersonFaceSort"
            >{{ personFaceSortLabel }}</button>
            <!-- Undo an accidental "x" -->
            <button
              v-if="personFaces.lastIgnored && (isPeopleAllView || personFaces.lastIgnored.personId === libConfig.person.id)"
              class="btn btn-xs h-7 mr-1 border border-base-content/15"
              title="Bring back the faces you just ignored"
              @click="undoLastIgnore()"
            >Undo</button>
            <!-- The person's ignored faces, each with a tick to restore -->
            <button
              v-if="libConfig.person.id !== -1 && (personFaces.ignored.size > 0 || personFaces.ignoredMode)"
              class="btn btn-xs h-7 mr-1 border"
              :class="personFaces.ignoredMode ? 'bg-base-content/10 border-base-content/30' : 'btn-ghost border-base-content/15 text-base-content/70'"
              :title="personFaces.ignoredMode ? 'Back to all photos of this person' : 'Faces you ignored for this person'"
              @click="toggleIgnoredMode"
            >Ignored ({{ personFaces.ignored.size.toLocaleString() }})</button>
            <TButton
              :icon="IconPerson"
              tooltip="Show faces"
              :selected="config.settings.grid.personFaces !== false"
              @click="config.settings.grid.personFaces = true"
            />
            <TButton
              :icon="IconPhoto"
              tooltip="Show whole pictures"
              :selected="config.settings.grid.personFaces === false"
              @click="config.settings.grid.personFaces = false"
            />
            <IconSeparator class="t-icon-size text-base-content/15" />
          </template>

          <!-- refresh file list -->
          <!-- Bugfix: need to update album files when the album is updated -->
          <!-- <TButton
            :icon="IconRefresh"
            :tooltip="$t('toolbar.tooltip.refresh')"
            :disabled="isIndexing || showQuickView"
            @click="updateContent()"
          /> -->
          
          <!-- grid size slider -->
          <div class="flex flex-row items-center gap-2 px-2 shrink-0 group">
            <SliderInput v-model="gridSizePosition"
              :id="usesColumnGrid ? 'thumbnail-columns' : 'thumbnail-size'"
              :min="0" :max="100" :step="1" label="" :slider_width="80"
              :disabled="isMapView"
            />
          </div>

          <!-- grid styles cycle -->
          <TButton
            :icon="[IconCard, IconTile, IconJustified, IconJustified][config.settings.grid.style]"
            :iconStyle="{
              transform: `rotate(${config.settings.grid.style === 3 ? 90 : 0}deg)`,
            }"
            :tooltip="localeMsg.settings.grid.style_options[config.settings.grid.style]"
            :selected="isGridLayoutView"
            :disabled="tempViewMode === 'map'"
            @click="cycleGridStyle"
          />

          <!-- toggle filmstrip -->
          <TButton
            :icon="IconFilmstrip"
            :iconStyle="{
              transform: `rotate(${config.settings.grid.previewPosition === 0 ? 180 : (config.settings.grid.previewPosition === 2 ? 90 : (config.settings.grid.previewPosition === 3 ? 270 : 0))}deg)`,
              transition: 'transform 0.3s ease-in-out'
            }"
            :tooltip="localeMsg.settings.grid.filmstrip_view.title"
            :selected="isFilmstripView"
            :disabled="tempViewMode === 'map'"
            @click="toggleFilmstripView"
          />

          <TButton
            :icon="IconMapDefault"
            :tooltip="$t('sidebar.map')"
            :selected="isMapView"
            @click="toggleMapView"
          />

          <IconSeparator class="t-icon-size text-base-content/15" />
          <!-- toggle select mode -->
          <TButton
            :icon="IconSelection"
            :tooltip="$t('toolbar.filter.select_mode')"
            :selected="selectMode"
            :disabled="isScanStreamingMode || isMapVisible"
            @click="handleSelectMode(!selectMode)"
          />

          <!-- toggle dedup panel -->
          <TButton
            v-if="PHOTO_DISCOVERY_ENABLED"
            :icon="IconSimilar"
            :tooltip="$t('toolbar.tooltip.open_dedup')"
            :selected="isDedupPanelOpen"
            :disabled="isScanStreamingMode"
            @click="toggleDedupPanel"
          />

          <!-- LAP-091: the Timeline ribbon (photos per month) under the toolbar -->
          <button
            v-if="!isPersonView"
            type="button"
            data-testid="toggle-date-histogram"
            :class="[
              'btn btn-ghost btn-xs h-7 px-2 mr-1 flex items-center gap-1 text-xs font-medium rounded-box transition-colors cursor-pointer select-none border',
              showDateHistogram
                ? 'bg-amber-400/20 text-amber-600 border-amber-400/40 hover:bg-amber-400/30'
                : 'text-base-content/70 border-base-content/10 hover:text-base-content hover:bg-base-100/40'
            ]"
            :title="showDateHistogram ? 'Hide the timeline' : 'Show the timeline: photos per month'"
            @click="showDateHistogram = !showDateHistogram"
          >
            <svg viewBox="0 0 16 16" class="w-4 h-4 shrink-0" fill="currentColor" aria-hidden="true">
              <rect x="1.5" y="9" width="2.2" height="5" rx="0.5" /><rect x="5" y="5" width="2.2" height="9" rx="0.5" />
              <rect x="8.5" y="7" width="2.2" height="7" rx="0.5" /><rect x="12" y="2.5" width="2.2" height="11.5" rx="0.5" />
            </svg>
            <span class="text-xs font-semibold">Timeline</span>
          </button>

          <!-- toggle info panel -->
          <button
            type="button"
            :class="[
              'btn btn-ghost btn-xs h-7 px-2 flex items-center gap-1 text-xs font-medium rounded-box transition-colors cursor-pointer select-none border',
              isInfoPanelOpen
                ? 'bg-primary/20 text-primary border-primary/30 hover:bg-primary/30'
                : 'text-base-content/70 border-base-content/10 hover:text-base-content hover:bg-base-100/40'
            ]"
            :title="`${isInfoPanelOpen ? $t('toolbar.tooltip.hide_info') : $t('toolbar.tooltip.show_info')} (${shortcut('meta.info')})`"
            @click="toggleInfoPanel"
          >
            <IconInformation class="w-4 h-4 shrink-0" :class="isInfoPanelOpen ? 'text-primary' : ''" />
            <span class="text-xs font-semibold">Info</span>
          </button>
        </div>
      </div>
    </div>

    <!-- Person actions stay separate from the general toolbar and remain visible while scrolling.
         They end where the right panel (and its splitter) begins, so the panel never covers them.
         Over the native grid the bar is as tall as its section header (80), not the page's (84),
         so it never hides the top of the first row of faces. -->
    <div
      v-if="isPersonView && (!isFoldersAllQuery() || Number(pinnedPersonSection?.groupId) > 0) && !showFilmstripLayout && !isMapContentVisible && !showWelcomeContent"
      class="absolute top-12 left-0 z-20 shadow-sm"
      :class="nativeGridOn ? 'h-[80px]' : 'h-[84px]'"
      :style="{ right: rightPanelLayoutVisible ? `${activeRightPanelWidth + 4}px` : '0px' }"
    >
      <PersonSectionHeader
        :person-id="Number(pinnedPersonSection?.groupId ?? libConfig.person.id)"
        :label="String(pinnedPersonSection?.label ?? libConfig.person.name ?? '')"
        :count="Number(pinnedPersonSection?.count ?? totalFileCount)"
      />
    </div>

    <!-- LAP-091 Option A: the Timeline ribbon - one bar per month (height = log of its photos),
         the amber lens on the month in view; a click or drag jumps the grid there -->
    <div
      v-if="dateHistogramVisible"
      data-testid="date-histogram-ribbon"
      class="absolute top-12 left-0 z-20 h-[62px] bg-base-300 border-b border-base-content/10 px-3 pt-1.5 pb-1 flex flex-col justify-between select-none"
      :style="{ right: rightPanelLayoutVisible ? `${activeRightPanelWidth + 4}px` : '0px' }"
    >
      <!-- the bars never grow wider than ~12 px: a year of weeks or a month of days keeps the
           look of the whole library's months (Build 43); bars and axis share one strip -->
      <div class="flex-1 flex flex-col justify-between mx-auto w-full" :style="{ maxWidth: `${Math.max(1, histogramBuckets.length) * 14}px` }">
        <div
          ref="histogramBarsRef"
          class="flex-1 flex items-end gap-[2px] h-[38px] relative cursor-pointer"
          @pointerdown="onHistogramPointer"
          @pointermove="onHistogramPointer"
        >
          <div
            v-for="b in histogramBuckets"
            :key="b.ym"
            :data-histogram-ym="b.ym"
            :data-histogram-unit="b.unit"
            :data-histogram-placeholder="b.count === 0 ? 'true' : undefined"
            :data-histogram-in-range="b.inRange ? 'true' : 'false'"
            class="flex-1 min-w-0"
            :class="b.count === 0 ? 'bg-neutral-400 rounded-t-[1px]' : ['rounded-t-[2px]', b.ym === activeHistogramYm || (b.inRange && b.count >= histogramMaxCount * 0.65)
              ? 'bg-amber-400' : (b.inRange ? 'bg-sky-500 hover:bg-amber-400' : 'bg-sky-300 hover:bg-amber-400')]"
            :style="{ height: b.count === 0 ? '4px' : Math.max(10, Math.round((Math.log1p(b.count) / histogramMaxLog) * 100)) + '%' }"
            :title="b.count ? `${histogramBucketName(b)}: ${b.count.toLocaleString()} photos` : `${histogramBucketName(b)}: 0 photos`"
          ></div>
          <span
            v-if="activeHistogramBucket"
            data-testid="date-histogram-lens"
            class="absolute -top-0.5 -translate-x-1/2 pointer-events-none bg-amber-400 text-black text-[10px] font-bold leading-4 px-1.5 rounded-[3px] whitespace-nowrap shadow"
            :style="{ left: histogramLensLeft }"
          >{{ histogramLensLabel }}</span>
          <span v-if="!histogramBuckets.length" class="m-auto text-[11px] text-base-content/50">{{ dateHistogramLoading ? 'Loading the timeline...' : 'No dated photos in this view' }}</span>
        </div>
        <div class="h-[15px] relative text-[10px] font-semibold text-base-content/60 border-t border-base-content/10">
          <button
            v-for="a in histogramAxis"
            :key="a.index"
            type="button"
            class="absolute top-0 -translate-x-1/2 hover:text-amber-500 cursor-pointer whitespace-nowrap"
            :style="{ left: `${(a.index + 0.5) / Math.max(1, histogramBuckets.length) * 100}%` }"
            data-histogram-axis
            :data-histogram-year="histogramUnit === 'month' ? a.label : undefined"
            @click="jumpToHistogramSlot(a.index)"
          >{{ a.label }}</button>
        </div>
      </div>
    </div>

    <!-- progress bar -->
    <div v-if="showTopProgressBar" class="absolute top-11 left-0 right-0 z-50">
      <ProgressBar :key="scanProgressSession" :percent="topProgressPercent" />
    </div>

    <!-- content view -->
    <div ref="contentViewDiv" class="relative flex-1 flex flex-row overflow-hidden">
      <div class="relative flex-1 flex flex-row overflow-hidden">
        <PhotoMapView
          v-if="mapViewMounted"
          v-show="isMapContentVisible"
          class="mt-12 flex-1 min-w-0 mb-[var(--lap-bottom-chrome)]"
          :active="isMapContentVisible"
          :query-params="mapQueryParams"
          :query-source="currentQuerySource"
          :collection-id="currentCollectionId"
          :file-ids="currentSearchFileIds"
          :restore-view="mapTempViewState"
          @open-cluster="openMapClusterTempView"
          @select-file="selectMapFile"
          @preview-file="openMapPreviewFile"
          @restored="mapTempViewState = null"
        />
        <div v-if="!isMapContentVisible" ref="gridViewDiv"
          :data-filmstrip-file-id="showFilmstripLayout ? fileList[selectedItemIndex]?.id : undefined"
          @wheel.capture="handleFilmstripWheel"
          :class="[
            'flex-1 flex',
            gridViewLayoutClass,
            showFilmstripLayout ? 'mt-12 mb-[var(--lap-bottom-chrome)]' : ''
          ]"
        >
          <div class="relative" 
            :class="{ 'flex-1': !showFilmstripLayout }"
            :style="{ 
              height: (showFilmstripLayout && !isFilmstripVertical) ? itemSize + 'px' : '',
              width: (showFilmstripLayout && isFilmstripVertical) ? itemWidth + 'px' : ''
            }"
          >
            <!-- grid view -->
            <div
              ref="gridScrollContainerRef"
              class="absolute w-full h-full"
              :style="isPersonView && !isPeopleAllView && !showFilmstripLayout ? { top: '84px', height: 'calc(100% - 84px)' } : (dateHistogramVisible ? { top: '62px', height: 'calc(100% - 62px)' } : undefined)"
            >
              <Welcome v-if="showWelcomeContent" />
              <GridView v-else ref="gridViewRef"
                :selected-item-index="selectedItemIndex"
                :fileList="gridRows"
                :timeline-data="timelineData"
                :sort-type="currentQueryParams.sortType"
                :selectMode="selectMode"
                :content-ready="contentReady"
                :initial-paint="searchFirstPaint"
                :empty-message="emptyFilesMessage"
                :empty-hint="emptyFilesHint"
                :layout-version="layoutVersion"
                :section-headers="gridSectionHeaders"
                :group-by="effectiveGroupBy"
                :group-selected-counts="groupSelectedCounts"
                :group-selection-loading="groupSelectionLoading"
                :folder-group-roots="folderGroupRoots"
                :query-source="currentQuerySource"
                :people-view="isPersonView || isPeopleAllQuery()"
                :album-view="isAlbumThumbnailView"
                :native-grid="nativeGridOn"
                :native-row-index="folderViewportRowIndex"
                :native-row-offset="activeFolderViewportPosition?.within || 0"
                :resume-position="!!activeFolderViewportPosition"
                :dedup-statuses="dedupStatuses"
                :dragged-file-ids="draggedFileIds"
                :grid-size="gridSize"
                :grid-columns="usesColumnGrid ? activeGridColumns : 0"
                @item-clicked="handleItemClicked"
                @item-dblclicked="handleItemDblClicked"
                @item-select-toggled="handleItemSelectToggled"
                @item-action="handleItemAction"
                @date-group-select="handleDateGroupSelect"
                @group-select-toggled="handleGroupSelectToggled"
                @visible-range-update="handleVisibleRangeUpdate"
                @scroll="handleGridScroll"
                @layout-update="handleLayoutUpdate"
                @grid-size-change="setGridSize"
                @item-drag-start="markContentInternalDrag"
                @item-drag="updateContentDragPosition"
                @item-drag-end="clearContentInternalDrag"
                @native-context="handleNativeGridContext"
              />
              <!-- Navigation buttons -->
              <div v-if="showFilmstripLayout"
                class="absolute z-10 inset-1 flex items-center justify-between pointer-events-none"
                :class="{ 'flex-col': isFilmstripVertical }"
              >
                <button 
                  :class="[
                    'p-2 rounded-full pointer-events-auto bg-base-100/30', 
                    selectedItemIndex > 0 ? 'text-base-content/70 hover:text-base-content hover:bg-base-100/70 cursor-pointer' : 'text-base-content/30'
                  ]"
                  @click="requestNavigate('prev')"
                  @dblclick.stop
                >
                  <component :is="isFilmstripVertical ? IconArrowUp : IconLeft" class="w-8 h-8" />
                </button>
                <button 
                  :class="[
                    'p-2 rounded-full pointer-events-auto bg-base-100/30', 
                    selectedItemIndex < fileList.length - 1 ? 'text-base-content/70 hover:text-base-content hover:bg-base-100/70 cursor-pointer' : 'text-base-content/30'
                  ]"
                  @click="requestNavigate('next')" 
                  @dblclick.stop
                >
                  <component :is="isFilmstripVertical ? IconArrowDown : IconRight" class="w-8 h-8" />
                </button> 
              </div>
            </div>
          </div>

          <div v-if="showFilmstripLayout"
            :class="isFilmstripVertical ? 'w-1 shrink-0' : 'h-1 shrink-0'"
          ></div>

          <!-- film strip preview -->
          <div v-if="showFilmstripLayout" ref="previewDiv"
            class="flex-1 bg-base-200 overflow-hidden"
          >
            <div v-if="selectedItemIndex >= 0 && selectedItemIndex < fileList.length"
              class="w-full h-full flex items-center justify-center"
            >
              <MediaViewer
                ref="filmStripMediaRef"
                @close="closeFilmstripFullScreen"
                :mode="1"
                :isFullScreen="false"
                :file="fileList[selectedItemIndex]"
                :nextFilePath="getNextImagePath(selectedItemIndex)"
                :hasPrevious="selectedItemIndex > 0"
                :hasNext="selectedItemIndex < fileList.length - 1"
                :fileIndex="selectedItemIndex"
                :fileCount="fileList.length"
                :isSlideShow="isSlideShow"
                :canSlideShow="true"
                :imageScale="imageScale"
                :imageMinScale="imageMinScale"
                :imageMaxScale="imageMaxScale"
                v-model:isZoomFit="filmStripZoomFit"
                @prev="performNavigate('prev')"
                @next="performNavigate('next')"
                @toggle-slide-show="toggleSlideShow"
                @scale="onScale"
                @item-action="handleItemAction"
                @view-background-change="setPreviewViewBackground"
                @slideshow-next="handleSlideshowNext"
              />
            </div>
          </div> <!-- film strip preview -->
        </div> <!-- grid view -->

        <!-- custom scrollbar -->
        <!-- below the Timeline ribbon (48 + 62 px) or a person's header (48 + 84 px), as the grid is -->
        <div v-if="!isMapVisible && !showWelcomeContent && !showFilmstripLayout && fileList.length > 0"
          class="shrink-0 mb-[var(--lap-bottom-chrome)]"
          :class="isPersonView && !isPeopleAllView ? 'mt-[132px]' : (dateHistogramVisible ? 'mt-[110px]' : 'mt-12')"
          data-testid="content-scrollbar"
        >
          <ScrollBar
            :total="scrollbarTotal"
            :pageSize="scrollbarPageSize"
            :modelValue="scrollPosition"
            :selectedIndex="scrollbarSelectedIndex"
            @update:modelValue="handleScrollUpdate"
            @select-item="handleTimelineSelectItem"
          ></ScrollBar>
        </div>

        <!-- Quick View Overlay -->
        <div v-if="showQuickView && fileList[selectedItemIndex]"
          class="absolute inset-0 z-60 flex items-center justify-center bg-base-200/95 backdrop-blur-lg overflow-hidden"
          :class="'mt-12 mb-[var(--lap-bottom-chrome)]'"
        >
          <div
            class="relative w-full h-full flex items-center justify-center"
            @mousemove="handleQuickViewMouseMove"
            @mouseleave="handleQuickViewMouseLeave"
          >
            <MediaViewer
              ref="quickViewMediaRef"
              :mode="0"
              :isFullScreen="false"
              :file="fileList[selectedItemIndex]"
              :nextFilePath="getNextImagePath(selectedItemIndex)"
              :hasPrevious="selectedItemIndex > 0"
              :hasNext="selectedItemIndex < fileList.length - 1"
              :fileIndex="selectedItemIndex"
              :fileCount="fileList.length"
              :isSlideShow="isSlideShow"
              :canSlideShow="true"
              :imageScale="imageScale"
              :imageMinScale="imageMinScale"
              :imageMaxScale="imageMaxScale"
              :showOverlayNav="false"
              v-model:isZoomFit="quickViewZoomFit"
              @prev="performNavigate('prev')"
              @next="performNavigate('next')"
              @toggle-slide-show="toggleSlideShow"
              @scale="onScale"
              @item-action="handleItemAction"
              @view-background-change="setPreviewViewBackground"
              @close="closeQuickPreview()"
              @slideshow-next="handleSlideshowNext"
            />
            <div class="absolute inset-1 z-90 flex items-center justify-between pointer-events-none">
              <button
                :class="[
                  'p-2 rounded-full bg-base-100/30 transition-opacity duration-200',
                  quickViewHoverLeft
                    ? (selectedItemIndex > 0
                      ? 'opacity-100 pointer-events-auto text-base-content/70 hover:text-base-content hover:bg-base-100/70 cursor-pointer'
                      : 'opacity-30 pointer-events-none cursor-default text-base-content/30')
                    : 'opacity-0 pointer-events-none'
                ]"
                :disabled="selectedItemIndex <= 0"
                @pointerdown.stop
                @click.stop="requestNavigate('prev')"
                @dblclick.stop
              >
                <IconLeft class="w-8 h-8" />
              </button>
              <button
                :class="[
                  'p-2 rounded-full bg-base-100/30 transition-opacity duration-200',
                  quickViewHoverRight
                    ? (selectedItemIndex < fileList.length - 1
                      ? 'opacity-100 pointer-events-auto text-base-content/70 hover:text-base-content hover:bg-base-100/70 cursor-pointer'
                      : 'opacity-30 pointer-events-none cursor-default text-base-content/30')
                    : 'opacity-0 pointer-events-none'
                ]"
                :disabled="selectedItemIndex >= fileList.length - 1"
                @pointerdown.stop
                @click.stop="requestNavigate('next')"
                @dblclick.stop
              >
                <IconRight class="w-8 h-8" />
              </button>
            </div>
          </div>
        </div>
      </div>

      <!-- info panel splitter -->
      <div v-if="rightPanelLayoutVisible"
        class="w-1 shrink-0 mt-12 cursor-col-resize splitter-indicator splitter-vertical"
        :class="{
          'mb-[var(--lap-bottom-chrome)]': true,
          'splitter-dragging': isDraggingInfoPanel,
        }" 
        @mousedown="startDraggingInfoPanelSplitter"
      ></div>

      <!-- info panel -->
      <div
        v-if="rightPanelMounted"
        class="relative shrink-0 flex flex-col"
        :style="{ width: rightPanelLayoutVisible ? activeRightPanelWidth + 'px' : '0px' }"
      >
        <div
          :class="[
            'absolute inset-y-0 right-0 z-20 flex flex-col transition-transform duration-200 ease-in-out bg-base-200 border-l border-base-content/5',
            rightPanelVisualVisible ? 'translate-x-0' : 'translate-x-full pointer-events-none',
          ]"
          :style="{ width: activeRightPanelWidth + 'px', top: '3rem', bottom: bottomChrome + 'px' }"
        >
          <DedupPane
            v-if="PHOTO_DISCOVERY_ENABLED && rightPanelContent === 'dedup'"
            ref="dedupPaneRef"
            :selected-file-id="fileList[selectedItemIndex]?.id"
            :dedup-scan-key="dedupScanKey"
            :similar-scan-key="similarScanKey"
            :similarity-threshold="similarPhotoGroupingThreshold"
            :dedup-query-params="dedupQueryParams"
            :dedup-collection-id="dedupCollectionId"
            :dedup-file-ids="dedupFileIds"
            @close="config.rightPanel.show = false"
            @select-file="handleDedupSelectFile"
            @preview-file="handleDedupPreviewFile"
            @trash-selected-duplicates="handleDedupTrashSelectedDuplicates"
            @trash-all-duplicates="handleDedupTrashAllDuplicates"
            @trash-selected-similar="handleDedupTrashSelectedSimilar"
            @compare-selected-photos="handleDedupCompareSelectedPhotos"
            @culling-status-updated="handleDedupCullingStatusUpdated"
            @dedup-status-updated="dedupStatuses = $event"
          />
          <SelectionPanel
            v-else-if="rightPanelContent === 'selection'"
            :file-count="fileList.length"
            :selected-files="selectionPreviewFiles"
            :selected-count="selectedCount"
            :selected-size="selectedSize"
            :query-source="currentQuerySource"
            :more-actions="selectionMenuItems"
            @close="handleSelectMode(false)"
            @select-all="selectAllInCurrentList"
            @select-none="selectNoneInCurrentList"
            @select-invert="invertSelectionInCurrentList"
            @move-within-library="showMoveTo = true"
            @move-to-folder="onMoveToFolder"
            @copy-to-folder="onCopyToFolder"
            @remove-from-collection="removeSelectedFromCollection"
            @trash="openTrashMsgbox()"
            @favorite-all="selectModeSetFavorites(true)"
            @unfavorite-all="selectModeSetFavorites(false)"
            @set-rating-all="selectModeSetRatings"
            @set-culling-all="selectModeSetCullingFlags"
            @tag-all="clickTag"
            @add-to-collection="clickAddToCollection"
            @comment-all="openCommentEditor"
            @rotate-all="clickRotate"
            @unselect-file="unselectFileFromSelection"
            @more-action="action => action()"
            @more-action-menu="handleMoreActionMenu"
          />
          <FileInfo
            v-else-if="rightPanelContent === 'info'"
            ref="fileInfoRef"
            :fileInfo="fileList[selectedItemIndex]" 
            @close="checkUnsavedChanges(() => config.rightPanel.show = false)" 
            @success="onFileSaved(true, $event)"
            @failed="onFileSaved(false)"
            @toggleFavorite="toggleFavorite"
            @setRating="setSelectedFileRating"
            @setCulling="setSelectedFileCullingFlag"
            @rotate="clickRotate"
            @quick-edit-tag="clickTag"
            @quick-edit-collection="clickAddToCollection"
            @quick-edit-comment="openCommentEditor"
            @navigate-folder="handleInfoNavigateFolder"
            @open-viewer="openSelectedInViewer"
            @navigate-metadata="handleNavigateMetadata"
            @navigate-person="handleNavigatePerson"
          />
        </div>
      </div>

    </div>

    <StatusBar
      v-if="config.settings.showStatusBar"
      :file-list="fileList"
      :selected-item-index="selectMode ? -1 : selectedItemIndex"
      :selected-file="statusSelectedFile"
      :total-file-count="selectMode && selectedCount > 0 ? selectedCount : statusFolderSection?.count ?? totalFileCount"
      :total-file-size="selectMode && selectedCount > 0 ? selectionStatusSummary?.size ?? selectedSize : statusFolderSection?.size ?? totalFileSize"
      :date-min="selectMode && selectedCount > 0 ? selectionStatusSummary?.min ?? null : statusFolderSection ? statusFolderSection.dateMin : statusDateRange?.min ?? null"
      :date-max="selectMode && selectedCount > 0 ? selectionStatusSummary?.max ?? null : statusFolderSection ? statusFolderSection.dateMax : statusDateRange?.max ?? null"
      :show-film-strip="showFilmstripLayout"
      :show-quick-view="showQuickView"
      :image-scale="imageDisplayScale"
      :scan-text="statusBarScanText"
      :show-update-icon="statusBarShowUpdateIcon"
      :is-update-animating="statusBarIsUpdateAnimating"
      :update-icon="statusBarUpdateIcon"
      :empty-message="statusBarEmptyMessage"
      :is-info-open="isInfoPanelOpen"
      :show-info-button="false"
      show-email-button
      @toggle-info="toggleInfoPanel"
      @toggle-scan="handleToggleScan"
      @send-email="sendSelectedByEmail"
    />


  </div>

  <!-- Picasa's Adjust Date and Time (LAP-049) -->
  <AdjustDateDialog
    v-if="adjustDate"
    :anchor-name="adjustDate.anchorName"
    :anchor-date="adjustDate.anchorDate"
    :count="adjustDate.ids.length"
    @cancel="adjustDate = null"
    @apply="applyAdjustDate"
  />

  <!-- Picasa's Create Picture Collage (LAP-049) -->
  <PictureCollageModal
    v-if="collage"
    :count="collage.ids.length"
    @cancel="collage = null"
    @create="applyCollage"
  />

  <!-- Picasa's Export Picture to Folder (LAP-049) -->
  <ExportFolderModal
    v-if="exportJob"
    :count="exportJob.ids.length"
    :default-folder="exportJob.defaultFolder"
    @cancel="exportJob = null"
    @export="applyExportToFolder"
  />

  <!-- Picasa's Make a Poster (LAP-049) -->
  <PosterModal
    v-if="poster"
    :name="poster.name"
    @cancel="poster = null"
    @create="applyPoster"
  />

  <!-- Picasa's Geotag (LAP-049) -->
  <GeotagDialog
    v-if="geotag"
    :count="geotag.ids.length"
    :latitude="geotag.latitude"
    :longitude="geotag.longitude"
    :place-name="geotag.placeName"
    @cancel="geotag = null"
    @apply="applyGeotag"
  />

  <!-- rename -->
  <MessageBox
    v-if="showRenameMsgbox"
    :title="$t('msgbox.rename_file.title')"
    :showInput="true"
    :inputText="renamingFileName.name"
    :inputPlaceholder="$t('msgbox.rename_file.placeholder')"
    :inputExtension="renamingFileName.ext"
    :needValidateInput="true"
    :OkText="$t('msgbox.rename_file.ok')"
    :cancelText="$t('msgbox.cancel')"
    :errorMessage="errorMessage"
    @ok="onRenameFile"
    @cancel="showRenameMsgbox = false"
    @reset="errorMessage = ''"
  />

  <RefreshFileInfoDialog
    v-if="fileRefreshSelection"
    :file-ids="fileRefreshSelection.ids"
    :library-id="fileRefreshSelection.libraryId"
    :finish-refresh="finishSelectedFileRefresh"
    @close="fileRefreshSelection = null"
  />

  <!-- move to -->
  <MoveTo
    v-if="showMoveTo"
    :title="`${$t('msgbox.move_to.title', { source: selectMode ? $t('toolbar.filter.select_count', { count: selectedCount.toLocaleString() }) : shortenFilename(fileList[selectedItemIndex]?.name || '', 32) })}`"
    :message="$t('msgbox.move_to.content')"
    :OkText="$t('msgbox.move_to.ok')" 
    :cancelText="$t('msgbox.cancel')"
    @ok="onMoveTo"
    @cancel="showMoveTo = false"
  />

  <FileConflictDialog
    v-if="fileConflictDialog.show"
    :name="fileConflictDialog.name"
    :destination="fileConflictDialog.destination"
    :showApplyAll="fileConflictDialog.showApplyAll"
    :allowReplace="fileConflictDialog.allowReplace"
    @resolve="resolveFileConflict"
  />

  <!-- move to trash -->
  <MessageBox
    v-if="showTrashMsgbox"
    :title="trashMsgboxTitle"
    :message="trashMsgboxMessage"
    :OkText="trashMsgboxOkText"
    :cancelText="$t('msgbox.cancel')"
    :warningOk="true"
    :checkboxText="$t('msgbox.permanent_delete.checkbox')"
    :checkboxChecked="deletePermanently"
    :isLoading="isTrashDeleting"
    @ok="handleTrashMsgboxOk"
    @cancel="closeTrashMsgbox"
    @checkbox-change="deletePermanently = $event"
  />

  <MessageBox
    v-if="showTrashFailedMsgbox"
    :title="$t('msgbox.trash_failed.title')"
    :message="trashFailedMsgboxMessage"
    :OkText="$t('msgbox.trash_failed.ok')"
    :cancelText="$t('msgbox.cancel')"
    :warningOk="true"
    @ok="confirmTrashFailedPermanentDelete"
    @cancel="cancelTrashFailedMsgbox"
  />

  <!-- opening many files in an external app -->
  <MessageBox
    v-if="showExternalOpenWarningMsgbox"
    :title="$t('msgbox.open_external_many.title', { count: pendingExternalOpen?.paths.length ?? 0 })"
    :message="$t('msgbox.open_external_many.message', { count: pendingExternalOpen?.paths.length ?? 0 })"
    :OkText="$t('msgbox.open_external_many.ok')"
    :cancelText="$t('msgbox.cancel')"
    :warningOk="true"
    @ok="confirmExternalOpen"
    @cancel="cancelExternalOpen"
  />

  <ExternalAppsDialog
    v-if="showExternalAppsDialog"
    @cancel="showExternalAppsDialog = false"
  />

  <!-- tag -->
  <TaggingDialog 
    v-if="showTaggingDialog"
    :fileIds="fileIdsToTag"
    position-key="edit-tag"
    @ok="updateFileHasTags"
    @states-changed="syncTagStates"
    @cancel="showTaggingDialog = false"
  />

  <!-- add to collection -->
  <AddToCollectionDialog
    v-if="showAddToCollectionDialog"
    :fileIds="fileIdsToAddToCollection"
    position-key="edit-collection"
    @applied="handleCollectionsAdded"
    @deleted="handleCollectionDeleted"
    @cancel="showAddToCollectionDialog = false"
  />

  <!-- comment -->
  <MessageBox
    v-if="showCommentMsgbox"
    :title="$t('msgbox.edit_comment.title')"
    :showInput="true"
    :inputText="commentInputText"
    :inputPlaceholder="$t('msgbox.edit_comment.placeholder')"
    :multiLine="true"
    :OkText="$t('msgbox.ok')"
    :cancelText="$t('msgbox.cancel')"
    position-key="edit-comment"
    @ok="onEditComment"
    @cancel="showCommentMsgbox = false"
  />

  <!-- Unsaved Changes Confirmation -->
  <MessageBox
    v-if="showUnsavedChangesMsgbox"
    :title="$t('msgbox.unsaved_changes.title') || 'Unsaved Changes'"
    :message="$t('msgbox.unsaved_changes.message') || 'You have unsaved changes. Do you want to save them?'"
    :OkText="$t('msgbox.image_editor.save') || 'Save'"
    :cancelText="$t('msgbox.cancel')"
    :thirdText="$t('msgbox.discard') || 'Discard'"
    :warningThird="true"
    @ok="confirmSave"
    @cancel="cancelDiscard"
    @third="confirmDiscard"
  />

  <IndexRecoveryDialog
    v-if="showIndexRecoveryMsgbox"
    :title="indexRecoveryTitle"
    :message="indexRecoveryMessage"
    :fileLabel="indexRecoveryFileLabel"
    :filePath="recoverySkipFilePath"
    :continueText="indexRecoveryOkText"
    :skipLabel="indexRecoverySkipLabel"
    :cancelText="$t('msgbox.cancel')"
    @continue="confirmIndexRecoveryContinue"
    @cancel="cancelIndexRecovery"
  />

  <!-- Drag-drop warning -->
  <MessageBox
    v-if="showDropWarning"
    :title="$t('msgbox.drop_import.title')"
    :message="$t('msgbox.drop_import.message')"
    :cancelText="''"
    @ok="showDropWarning = false"
    @cancel="showDropWarning = false"
  />

  <!-- Drop overlay -->
  <div v-if="isDragOver && acceptDrops" class="drop-overlay">
    <div class="drop-overlay-content">
      <IconDownload class="w-16 h-16"/>
      <span>{{ $t('msgbox.drop_import.overlay') }}</span>
    </div>
  </div>

  <Teleport to="body">
    <div class="print-only">
      <img
        v-if="printImageSrc"
        ref="printImageRef"
        :src="printImageSrc"
        alt=""
      />
    </div>
  </Teleport>

  <!-- Pops a More-actions submenu parent's children (e.g. "Open in external
       app...") at the clicked toolbar button, reusing ContextMenu's submenu
       rendering and the same multi-select menu actions. The trigger is empty;
       it's opened at button coordinates by handleMoreActionMenu, and its popup
       teleports to <body>. -->
  <!-- The native grid's right-click menu: the same items as a page tile's menu. -->
  <div class="hidden">
    <ContextMenu
      ref="nativeTileMenuRef"
      :iconMenu="null"
      :menuItems="() => nativeTileMenuItems"
    >
      <template #trigger><span></span></template>
    </ContextMenu>
  </div>
  <div class="hidden">
    <ContextMenu
      ref="moreActionMenuRef"
      :iconMenu="null"
      :menuItems="moreActionMenuItems"
    >
      <template #trigger><span></span></template>
    </ContextMenu>
  </div>
  <!-- LAP-064: Picasa's pull-out, bottom right, with each photo as the scan reaches it. A page
       element over the native grid, so GridView leaves a hole for it (nativeGridHoles finds it with
       elementFromPoint: it must keep pointer events, or it is missed and drawn over). -->
  <Transition enter-from-class="translate-y-4 opacity-0" leave-to-class="translate-y-4 opacity-0"
    enter-active-class="transition duration-200" leave-active-class="transition duration-300">
    <div v-if="scanPreviewShown" data-scan-preview
      class="fixed right-3 z-50 w-72 flex items-center gap-2 p-2 rounded-box bg-base-200/95 border border-base-content/10 shadow-lg"
      :style="{ bottom: `${bottomChrome + 8}px` }">
      <img :key="scanPreview.fileId" :src="scanPreview.src" class="w-14 h-14 object-cover rounded shrink-0 bg-base-300" alt="" />
      <div class="min-w-0 text-xs leading-tight">
        <div class="font-medium truncate" :title="scanPreview.name">{{ scanPreview.name }}</div>
        <div class="text-base-content/60 truncate" :title="scanPreview.folderPath">{{ scanPreview.folder }}</div>
        <div class="text-base-content/50 mt-0.5">Scanning: {{ scanPreview.processed.toLocaleString() }}<template v-if="scanPreview.total > 0"> of {{ scanPreview.total.toLocaleString() }}</template></div>
      </div>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { cancelPlainSearch, plainSearchRevision, plainSearchSubmission, waitForPlainSearchCancellation } from '@/common/plainSearch';
import { normalizeSearchFilters } from '@/common/searchFilters';
import { attachSearchReasons, partitionTextMatches } from '@/common/searchMatchReasons';
import { searchTimeline } from '@/common/searchTimeline';
import { prepareSearchThumbnails, cancelSearchThumbnailPreparation } from '@/common/searchThumbnails';
const emit = defineEmits(['edit-requested']);

import { ref, watch, computed, createVNode, onMounted, onBeforeUnmount, nextTick, render, markRaw } from 'vue';
import { emit as tauriEmit, listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import { ask, open as openDialog } from '@tauri-apps/plugin-dialog';
import { WebviewWindow } from '@tauri-apps/api/webviewWindow';
import { PREVIEW_WINDOW_FOCUS_RESTORED } from '@/common/previewWindow';
import { useI18n } from 'vue-i18n';
import { useToast } from '@/common/toast';
import { useUIStore } from '@/stores/uiStore';
import { getAlbum, getAllAlbums, recountAlbum, getQueryCountAndSum, getQueryTimeLine, getQueryFiles, getFilesByIds, getSelectionSummary, getGroupedQueryRows, getGroupedFilePosition, getGroupFileIds, getQueryFileIds, syncAlbumFolderMtimes,
         getSmartQueryCountAndSum, getSmartQueryTimeLine, getSmartQueryFiles, getSmartGroupedQueryRows, getSmartGroupFileIds, getSmartQueryFileIds, getSmartQueryFilePosition,
         copyImages, renameFile, moveFile, moveFileOutsideLibrary, copyFile, deleteFile, deleteFilePermanently, batchDeleteFiles, editFileComment, getFileThumb, getFileThumbs, getFileInfo,
         setFileRotate, setFileFavorite, setFileRating, setFileCullingFlag, setFileHidden, setShowHiddenPictures, batchUpdateFileMetadata, getTagsForFile, getTagGroupName, searchSimilarImages, generateEmbedding,
         revealPath, getTagName, indexAlbum, listenIndexProgress, listenIndexFinished, setAlbumCover, setDesktopWallpaper,
         updateFileInfo, importFile, importUrl, importFileBytes, getDragPayload, importClipboard, addFileToDb, checkFileExists, cancelIndexing as cancelIndexingApi, selectFolder, getFacesForFile, listenFaceIndexProgress,
         openFilesWithApp, getAppConfig, getIndexRecoveryInfo, clearIndexRecoveryInfo, setLastSelectedItemIndex,
         dedupDelete, getQueryFilePosition, getFolderSearchExcluded,
         listCollections, createCollection, addFilesToCollection, removeFilesFromCollection, getFileCollections, getCollectionCountAndSum, getCollectionFiles, getCollectionGroupedQueryRows, getCollectionGroupFileIds, getCollectionQueryFileIds, fetchFolder, isDirectoryAccessible, isDirectoryEmpty, checkAlbumAccessibility, addTagToFile, restoreImageRecipe, nativeGridSelect, nativeGridShow, nativeGridScrollTo, nativeGridScrollRatio, nativeGridRefresh, nativeGridMarks, emailFilesDraft, adjustFilesTakenDate, setFilesLocation, createPictureCollage, exportPicturesToFolder, createPosterTiles, getDateHistogram } from '@/common/api';
import { config, libConfig } from '@/common/config';
import {
  gridSizeFromPosition,
  gridSizePositionFromGridSize,
  normalizeGridSizePosition,
  thumbnailProfile,
} from '@/common/thumbnailProfiles';
import { getShortcutLabel, matchesShortcut, ShortcutActionId, ShortcutPlatform, VIEW_BACKGROUND_SHORTCUTS } from '@/common/shortcuts';
import { getSmartTagById } from '@/common/smartTags';
import { clearFolderFileCounts, setFolderFileCount } from '@/composables/useAlbumSelection';
import { createEmptyLibraryCounts } from '@/stores/libraryStore';
import { getAlbumScanState, getAlbumScanIcon, shouldAnimateAlbumScanIcon } from '@/common/scanStatus';
import { CULLING, DATE_SORT, GROUP, LIB_ITEM, RATE, SIDEBAR } from '@/common/constants';
import { isWin, isMac, isLinux, setTheme, separator,
         formatFileSize, formatDate, getCalendarDateRange, formatFolderBreadcrumb, getThumbnailDataUrl, getAssetSrc, getPreviewUrl,
         getCachedThumbnailDataUrl, getLapUrl, imageEditState,
         clearCachedThumbnailDataUrl,
         extractFileName, combineFileName, getFolderPath, getFolderName, getSelectOptions, 
         shortenFilename, getSlideShowInterval, getFullPath, normalizePathForCompare, isWithinRootPath, shouldUseBackendPreview, isEditableTarget, editHistoryAction, getThumbLibraryId, getThumbUrl } from '@/common/utils';

import DropDownSelect from '@/components/DropDownSelect.vue';
import ProgressBar from '@/components/ProgressBar.vue';
import GridView  from '@/components/GridView.vue';
import PersonSectionHeader from '@/components/PersonSectionHeader.vue';
import PhotoMapView from '@/components/PhotoMapView.vue';
import ContextMenu from '@/components/ContextMenu.vue';
import { useFileMenuItems, copiedEffectsState } from '@/common/fileMenu';
import Welcome from '@/components/Welcome.vue';
import MediaViewer from '@/components/MediaViewer.vue';
import MessageBox from '@/components/MessageBox.vue';
import RefreshFileInfoDialog from '@/components/RefreshFileInfoDialog.vue';
import { fileInfoRevision } from '@/common/fileInfoRefresh';
import IndexRecoveryDialog from '@/components/IndexRecoveryDialog.vue';
import MoveTo from '@/components/MoveTo.vue';
import TButton from '@/components/TButton.vue';
import TaggingDialog from '@/components/TaggingDialog.vue';
import AddToCollectionDialog from '@/components/AddToCollectionDialog.vue';
import AdjustDateDialog from '@/components/AdjustDateDialog.vue';
import GeotagDialog from '@/components/GeotagDialog.vue';
import PictureCollageModal from '@/components/PictureCollageModal.vue';
import ExportFolderModal from '@/components/ExportFolderModal.vue';
import PosterModal from '@/components/PosterModal.vue';
import { pictureDir, join as joinPath } from '@tauri-apps/api/path';
import ExternalAppsDialog from '@/components/ExternalAppsDialog.vue';
import FileInfo from '@/components/FileInfo.vue';
import Breadcrumb from '@/components/Breadcrumb.vue';
import DedupPane from '@/components/DedupPane.vue';
import { PHOTO_DISCOVERY_ENABLED } from '@/common/discoveryFeatures';
import SelectionPanel from '@/components/SelectionPanel.vue';
import FileConflictDialog from '@/components/FileConflictDialog.vue';
import ScrollBar from '@/components/ScrollBar.vue';
import SliderInput from '@/components/SliderInput.vue';
import StatusBar from '@/components/StatusBar.vue';
import { bottomChromePx } from '@/common/layout';
import { loadPersonFaces, personFaces, resolveSuggestions, excludePersonFiles, undoLastIgnore, undoIgnore, startPeopleSession, ensurePersonFaces, whenPersonFacesLoaded, isNamedPersonName } from '@/common/personFaces';
import { loadFolderSections, folderSectionOf, folderSections, FOLDER_VIEW_SORT } from '@/common/folderSections';
import { hoveredFolder } from '@/common/thumbPrefetch';

import {
  IconFolders,
  IconGroup,
  IconFiles,
  IconFolder,
  IconFolderCog,
  IconTag,
  IconBolt,
  IconLocation,
  IconCameraAperture,
  IconLeft,
  IconRight,
  IconSeparator,
  IconCard,
  IconTile,
  IconJustified,
  IconFilmstrip,
  IconMapDefault,
  IconSelection,
  IconInformation,
  IconSearch,
  IconPhotoSearch,
  IconPersonSearch,
  IconFolderSearch,
  IconCalendar,
  IconCalendarMonth,
  IconCalendarDay,
  IconArrowUp,
  IconArrowDown,
  IconDownload,
  IconPrev,
  IconAdd,
  IconFlag,
  IconFlagFilled,
  IconFlagOff,
  IconStar,
  IconStarFilled,
  IconSimilar,
  IconCamera,
  IconHeartFilled,
  IconHistory,
  IconBookmark,
  IconFileSearch,
  IconPerson,
  IconPhoto,
  IconSortingAsc,
  IconSortingDesc,
  IconSortingShuffle,
  IconFilter,
} from '@/common/icons';

const thumbnailPlaceholder = new URL('@/assets/images/image-file.png', import.meta.url).href;

const props = defineProps({
  titlebar: String,
  libraryEmpty: Boolean
});

/// i18n
const { locale, messages, t } = useI18n();
const localeMsg = computed(() => messages.value[locale.value] as any);
const uiStore = useUIStore();
// Status line plus photo tray height the grid and panels must clear.
const bottomChrome = computed(() => bottomChromePx(config.settings.showStatusBar));

const contentTitle = ref("");

const titleSegments = computed(() => {
  if (!contentTitle.value) return [];
  const parts = contentTitle.value.split(' > ');
  return parts.length > 1 ? parts : [contentTitle.value];
});

const titleBreadcrumbItems = computed(() =>
  titleSegments.value.map((label, index) => ({
    label,
    path: String(index),
  }))
);

function handleTitleBreadcrumbNavigate(path: string) {
  const segmentIndex = Number(path);
  if (!Number.isInteger(segmentIndex)) return;

  if (segmentIndex === titleSegments.value.length - 1) {
    handleTitleClick();
    return;
  }

  handleBreadcrumbClick(segmentIndex);
}

function handleBreadcrumbClick(segmentIndex: number) {
  if (tempViewMode.value === 'album') {
    const segments = titleSegments.value;
    if (segmentIndex < 0 || segmentIndex >= segments.length - 1) return;

    const currentPath = currentQueryParams.value.searchFolder || '';
    if (!currentPath) return;

    const pathParts = currentPath.split(separator);
    const levelsToGoUp = segments.length - 1 - segmentIndex;
    const targetPath = pathParts.slice(0, Math.max(0, pathParts.length - levelsToGoUp)).join(separator);

    if (!targetPath || targetPath === currentPath) return;

    // Update breadcrumb title immediately to reflect parent navigation in temp album mode.
    contentTitle.value = segments.slice(0, segmentIndex + 1).join(' > ');

    const requestId = ++currentContentRequestId;
    clearContentRows();
    totalFileCount.value = 0;
    totalFileSize.value = 0;
    scrollPosition.value = 0;
    selectedItemIndex.value = 0;
    if (gridViewRef.value) {
      gridViewRef.value.scrollToPosition(0);
    }

    getFileList({ searchFolder: targetPath }, requestId);
    return;
  }

  const sidebarIndex = config.main.sidebarIndex;

  // Location: clicking parent segment navigates to admin1 only
  if (sidebarIndex === SIDEBAR.LOCATION) {
    if (segmentIndex === 0) {
      libConfig.location.name = null;
    }
    return;
  }

  // Camera: clicking parent segment navigates to make only
  if (sidebarIndex === SIDEBAR.CAMERA) {
    if (segmentIndex === 0) {
      if (!config.camera.isCamera) {
        (libConfig.camera as any).lensModel = null;
      } else {
        libConfig.camera.model = null;
      }
    }
    return;
  }

  // Album folders: navigate to parent folder
  if (sidebarIndex === SIDEBAR.ALBUM) {
    const segments = titleSegments.value;
    // The first segment is the album/folder root name.
    // Remaining segments are relative path components.
    // To navigate to segmentIndex, we rebuild the folder path.
    const currentPath = libConfig.album.folderPath || '';

    if (!currentPath) return;

    // Split the current path to reconstruct the target path
    const pathParts = currentPath.split(separator);
    // segments[0] = root folder name, segments[1..] = path parts after root
    // segmentIndex=0 means navigate to root, so we go up (segments.length - 1 - segmentIndex) levels
    const levelsToGoUp = segments.length - 1 - segmentIndex;
    const targetPath = pathParts.slice(0, pathParts.length - levelsToGoUp).join(separator);

    // Update title immediately for responsive UI, defer folderPath update to
    // the expand-album-folder event handler so folderId stays consistent.
    contentTitle.value = segments.slice(0, segmentIndex + 1).join(' > ');
    tauriEmit('expand-album-folder', { albumId: libConfig.album.id, folderPath: targetPath });
  }
}

// album's folder mode
const isCurrentFolderExcluded = ref(false);
const isCurrentFolderMissing = ref(false);
// The shown folder has no files on disk at all (checked only when the grid came back empty).
const isCurrentFolderEmpty = ref(false);
let folderEmptyProbe = 0;

const showFolderFiles = computed(() =>
  Boolean(config.main.sidebarIndex === SIDEBAR.ALBUM && libConfig.album.id && libConfig.album.id > 0 && !libConfig.album.selected)
);

const scanProgressSession = ref(0);

// div elements
const contentRootRef = ref<HTMLElement | null>(null);
const contentViewDiv = ref<HTMLDivElement | null>(null);
const gridViewDiv = ref<HTMLDivElement | null>(null);
const isContentHovered = ref(false);

// file list
const fileList = ref<any[]>([]);
const contentReady = ref(false);  // true after current view's content has loaded (empty or not), reset on navigation
const searchFirstPaint = ref(false);
const groupedRows = ref<any[]>([]);
const totalFileCount = ref(0);    // total files' count
const totalRowCount = ref(0);     // total render rows' count (group headers + files)
const totalFileSize = ref(0);     // total files' size
// First / last picture date of the view (Picasa status bar). Tagged with the count it was
// read for, so a later count from another path never shows a stale range.
const totalDateRange = ref<{ count: number; min: number | null; max: number | null }>({ count: -1, min: null, max: null });
const statusDateRange = computed(() =>
  totalDateRange.value.count === totalFileCount.value ? totalDateRange.value : null
);
const statusFolderSection = computed(() => isFoldersAllQuery() && config.main.sidebarIndex === SIDEBAR.ALBUM
  ? folderSectionOf(libConfig.album.folderPath) : null);

const selectedItemIndex = ref(-1);
let pendingInitialSelectedIndex = -1;
let startupFolderPosition = !uiStore.startupContentReady ? normalizeFolderPosition(libConfig.album.position) : null;
let startupVisibleRange: { startIndex: number; endIndex: number } | null = null;
let hasRestoredInitialSelection = false;

// mutil select mode
const selectMode = ref(false);
const keyboardSelectionKeepsPanelClosed = ref(false);
const selectedCount = ref(0);
const selectedSize = ref(0);  // selected files size
const selectionChunkSize = computed(() => Number(config.main?.selectionChunkSize) || 200);
const isRealFileItem = (item: any) => !!item && !item.isPlaceholder && typeof item.id === 'number';
const isPendingFileItem = (item: any) => !item || item.isPlaceholder;

function createVirtualFileSlots(count: number) {
  return new Array(Math.max(0, Number(count || 0))).fill(null);
}
const isGroupRow = (item: any) => item?.type === 'group';
const isItemRow = (item: any) => item?.type === 'item';
const selectedFileIds = markRaw(new Set<number>());
const selectionVersion = ref(0);
const selectedFilesVersion = ref(0);
const selectionPreviewFiles = ref<any[]>([]);
const SELECTION_PREVIEW_LIMIT = 19;
let selectionPreviewRequestId = 0;
type SelectionRestoreState = {
  selectedIds: Set<number>;
  selectedSizes: Map<number, number>;
  selectedSize: number;
  viewportFileId: number;
  fallbackFileId: number;
  refreshSizes?: boolean;
};
let pendingSelectionRestore: SelectionRestoreState | null = null;
let isRestoringSelection = false;
let pendingFocusedFileId: number | null = null;
let isRestoringFocusedFile = false;
const setItemSelected = (index: number, selected: boolean) => {
  if (index < 0 || index >= fileList.value.length) return;
  if (!fileList.value[index] && !ensureGroupedFileAtIndex(index)) return;
  const item = fileList.value[index];
  if (!item) return;
  const fileId = Number(item?.id || 0);
  const previous = fileId > 0 ? selectedFileIds.has(fileId) : Boolean(item?.isSelected);
  if (previous === selected) {
    item.isSelected = selected;
    return;
  }
  item.isSelected = selected;
  if (fileId > 0) {
    if (selected) selectedFileIds.add(fileId);
    else selectedFileIds.delete(fileId);
  }
  mirrorSelectionToCopies(fileId, index, selected);
  applySelectionDelta(item, selected ? 1 : -1);
};
// People view: the same photo in other sections shows the same selection.
const peopleFileIndexes = new Map<number, number[]>();
function mirrorSelectionToCopies(fileId: number, index: number, selected: boolean) {
  for (const other of peopleFileIndexes.get(fileId) || []) {
    if (other !== index && fileList.value[other]) fileList.value[other].isSelected = selected;
  }
}
function notePeopleFileIndex(fileId: number, fileIndex: number) {
  if (!fileId) return;
  const list = peopleFileIndexes.get(fileId);
  if (!list) peopleFileIndexes.set(fileId, [fileIndex]);
  else if (!list.includes(fileIndex)) list.push(fileIndex);
}
const getActionableSelectedItems = () => {
  // The People view lists a photo once per named person in it: act on each file once.
  const seen = new Set<number>();
  return fileList.value.filter(item => {
    if (!isRealFileItem(item) || !(item.isSelected || selectedFileIds.has(Number(item.id)))) return false;
    if (seen.has(Number(item.id))) return false;
    seen.add(Number(item.id));
    return true;
  });
};
const selectedFiles = computed(() => {
  selectedFilesVersion.value;
  return selectMode.value ? getActionableSelectedItems() : [];
});

async function refreshSelectionPanelPreviews() {
  const requestId = ++selectionPreviewRequestId;
  if (!selectMode.value || selectedFileIds.size === 0) {
    selectionPreviewFiles.value = [];
    return;
  }

  const previewIds = Array.from(selectedFileIds).slice(0, SELECTION_PREVIEW_LIMIT);
  const filesById = new Map(getActionableSelectedItems().map(file => [Number(file.id), file]));
  const missingIds = previewIds.filter(id => !filesById.has(id));
  if (missingIds.length > 0) {
    const fetchedFiles = await getFilesByIds(missingIds);
    if (requestId !== selectionPreviewRequestId) return;
    for (const file of fetchedFiles || []) {
      const fileId = Number(file?.id || 0);
      if (fileId > 0) filesById.set(fileId, file);
    }
  }

  const previews = previewIds.map(id => filesById.get(id)).filter(Boolean);
  if (requestId !== selectionPreviewRequestId) return;
  selectionPreviewFiles.value = previews;
  await getFileListThumb(previews, 0, 4);
}

watch([selectMode, selectedFilesVersion], () => {
  void refreshSelectionPanelPreviews();
});
const selectionStatusSummary = ref<{ size: number; min: number | null; max: number | null } | null>(null);
const statusSelectedFile = computed(() => {
  if (!selectMode.value || selectedCount.value !== 1) return null;
  const id = selectedFileIds.values().next().value;
  return selectionPreviewFiles.value.find(file => Number(file.id) === id) ?? null;
});
watch([selectMode, selectionVersion], ([active], _previous, onCleanup) => {
  selectionStatusSummary.value = null;
  if (!active || selectedFileIds.size === 0) return;
  let cancelled = false;
  const timer = setTimeout(async () => {
    try {
      const [, size, min, max] = await getSelectionSummary(Array.from(selectedFileIds));
      if (!cancelled) selectionStatusSummary.value = { size, min, max };
    } catch (error) {
      console.error('Selection status summary error:', error);
    }
  }, 80);
  onCleanup(() => { cancelled = true; clearTimeout(timer); });
});
const getMediaKind = (items: any[]): 'image' | 'video' | 'mixed' | 'empty' => {
  let hasImage = false;
  let hasVideo = false;
  for (const item of items) {
    if (item?.file_type === 1 || item?.file_type === 3) hasImage = true;
    else if (item?.file_type === 2) hasVideo = true;
    if (hasImage && hasVideo) return 'mixed';
  }
  if (hasImage) return 'image';
  if (hasVideo) return 'video';
  return 'empty';
};
const selectionMediaKind = computed(() => getMediaKind(selectedFiles.value));
type ImageViewerSession =
  | { mode: 'normal' }
  | { mode: 'compare'; files: any[] };

// A comparison window owns a snapshot of the selected files. Background content
// refreshes must not replace that source with the live file list.
const imageViewerSession = ref<ImageViewerSession>({ mode: 'normal' });
// True while the separate image viewer window exists, so selection changes can
// push updates without an async window lookup when no viewer is open.
const isImageViewerWindowOpen = ref(false);

function removeDeletedFilesFromImageViewerSession(fileIds: number[]) {
  const session = imageViewerSession.value;
  if (session.mode !== 'compare') return undefined;
  const deletedIds = new Set(fileIds);
  const files = session.files.filter(file => !deletedIds.has(Number(file.id)));
  if (files.length === session.files.length) return undefined;
  imageViewerSession.value = {
    ...session,
    files,
  };
  return files.length;
}

const fileRefreshSelection = ref<{ ids: number[]; libraryId: string } | null>(null);
function startSelectedFileRefresh() {
  if (fileRefreshSelection.value || selectedFileIds.size === 0) return;
  fileRefreshSelection.value = { ids: Array.from(selectedFileIds), libraryId: libConfig._libraryId };
}
async function finishSelectedFileRefresh() {
  const selection = fileRefreshSelection.value;
  if (!selection || selection.libraryId !== libConfig._libraryId) return;
  for (const id of selection.ids) clearCachedThumbnailDataUrl(id, config.settings.thumbnailSize);
  fileInfoRevision.value++;
  // updateContent dispatches list queries without awaiting their completion.
  // Restore selection from the contentReady watcher, never from a transient
  // empty list while those queries are still loading.
  await updateContent(true, true);
}

const copiedEffects = ref<any | null>(null);
watch(copiedEffects, (val) => {
  copiedEffectsState.value = Boolean(val);
});

const selectionMenuItems = useFileMenuItems(
  ref<any>(null),
  localeMsg,
  isMac,
  t,
  // Selection-menu actions act on the whole selection, never a single index.
  (action: string) => handleItemAction({ action, index: -1 }),
  {
    selectMode: ref(true),
    selectionMediaKind,
    selectionCount: selectedCount,
    hasCopiedEffects: computed(() => Boolean(copiedEffects.value)),
  },
);

const moreActionMenuRef = ref<InstanceType<typeof ContextMenu> | null>(null);
const moreActionMenuItems = ref<any[]>([]);
// Opens a More-actions submenu parent's children (e.g. "Open in external
// app...") at the clicked toolbar button, reusing ContextMenu's submenu
// rendering and the same multi-select menu actions.
function handleMoreActionMenu(item: any, event: MouseEvent) {
  const children = item?.children;
  if (!Array.isArray(children) || children.length === 0) return;
  moreActionMenuItems.value = children;
  const rect = (event.currentTarget as HTMLElement | null)?.getBoundingClientRect();
  const x = rect ? rect.left : event.clientX;
  const y = rect ? rect.bottom : event.clientY;
  // Let the bound menuItems prop flush to the child before it measures/opens.
  void nextTick(() => moreActionMenuRef.value?.open?.(x, y));
}

const groupedModeActive = ref(false);
const selectedFolderHasChildren = ref(true);
const gridRows = computed(() => groupedModeActive.value && !isFilmstripView.value ? groupedRows.value : fileList.value);
const gridSectionHeaders = computed(() => groupedModeActive.value && !isFilmstripView.value
  ? groupedTimelineGroups.value.map(group => ({
    index: Number(group.rowIndex || 0),
    notice: Boolean(groupedRows.value[Number(group.rowIndex || 0)]?.notice),
    personHeader: sectionHeaderFields(String(group.groupId)).personHeader,
    folderHeader: sectionHeaderFields(String(group.groupId)).folderHeader,
  })) : []);
const groupFileIdsCache = new Map<string, number[]>();
const groupedTimelineGroups = ref<any[]>([]);
const folderGroupRoots = ref<Array<{ path: string; name?: string }>>([]);
const groupSelectedCountMap = ref<Record<string, number>>({});
const groupSelectedSizeMap = ref<Record<string, number>>({});
const groupSelectedCounts = computed(() => groupSelectedCountMap.value);
const groupSelectionLoading = ref<Record<string, boolean>>({});
const fileIdToGroupId = new Map<number, string>();
const groupMetaMap = new Map<string, { count: number; size: number }>();
const LARGE_BATCH_CONFIRM_THRESHOLD = 1000;
const FILE_OPERATION_CONCURRENCY = 8;

function clearSelectionForFileListUpdate() {
  if (pendingSelectionRestore) {
    clearLoadedSelectionFlags();
    lastSelectedIndex.value = -1;
    keyboardSelectionAnchorIndex.value = -1;
    groupSelectedCountMap.value = {};
    groupSelectedSizeMap.value = {};
    return;
  }
  selectMode.value = false;
  resetSelectionSummary();
  lastSelectedIndex.value = -1;
  keyboardSelectionAnchorIndex.value = -1;
  groupSelectedCountMap.value = {};
  groupSelectedSizeMap.value = {};
}

function captureSelectionForFileListRefresh() {
  if (!selectMode.value) return;

  const selectedSizes = new Map<number, number>();
  for (const file of fileList.value) {
    const fileId = Number(file?.id || 0);
    if (fileId > 0 && selectedFileIds.has(fileId)) {
      selectedSizes.set(fileId, Number(file?.size || 0));
    }
  }
  const activeFileId = Number(fileList.value[selectedItemIndex.value]?.id || 0);
  pendingSelectionRestore = {
    selectedIds: new Set(selectedFileIds),
    refreshSizes: Boolean(fileRefreshSelection.value),
    selectedSizes,
    selectedSize: selectedSize.value,
    viewportFileId: activeFileId,
    fallbackFileId: Number(selectedFileIds.values().next().value || 0),
  };
}

async function restoreSelectionAfterFileListRefresh() {
  const restoreState = pendingSelectionRestore;
  if (!restoreState || isRestoringSelection || !contentReady.value) return;
  if (fileList.value.length === 0) {
    pendingSelectionRestore = null;
    resetSelectionSummary();
    // Only metadata refresh promises to keep multi-select on an empty result.
    // Other refresh flows must not override the current mode here.
    if (restoreState.refreshSizes) selectMode.value = true;
    return;
  }

  isRestoringSelection = true;
  const requestId = currentContentRequestId;
  let retryForNewerRefresh = false;
  try {
    const currentIds = await getCurrentQueryFileIds();
    if (requestId !== currentContentRequestId || pendingSelectionRestore !== restoreState) {
      retryForNewerRefresh = true;
      return;
    }

    // A failed ID query must not look like an empty query: doing so clears a
    // valid selection during a transient backend error.
    if (!Array.isArray(currentIds)) return;
    const currentFileIds = currentIds;
    const availableIds = new Set(
      currentFileIds
        .map(Number)
        .filter(id => Number.isFinite(id) && id > 0),
    );
    const nextSelectedIds = new Set(
      Array.from(restoreState.selectedIds).filter(id => availableIds.has(id)),
    );

    // A metadata refresh may change sizes, including files outside loaded rows.
    if (restoreState.refreshSizes) {
      const ids = Array.from(nextSelectedIds);
      for (let offset = 0; offset < ids.length; offset += 200) {
        const files = await getFilesByIds(ids.slice(offset, offset + 200));
        if (requestId !== currentContentRequestId || pendingSelectionRestore !== restoreState) {
          retryForNewerRefresh = true;
          return;
        }
        if (!Array.isArray(files)) return;
        for (const file of files) restoreState.selectedSizes.set(Number(file.id), Number(file.size || 0));
      }
    }

    const viewportFileId = availableIds.has(restoreState.viewportFileId)
      ? restoreState.viewportFileId
      : (nextSelectedIds.has(restoreState.fallbackFileId)
        ? restoreState.fallbackFileId
        : Number(nextSelectedIds.values().next().value || 0));
    const fallbackIndex = viewportFileId <= 0
      ? -1
      : (groupedModeActive.value
        ? await resolveGroupedFileIndex(viewportFileId)
        : currentFileIds.findIndex(
            (fileId: number) => Number(fileId) === viewportFileId,
          ));
    if (requestId !== currentContentRequestId || pendingSelectionRestore !== restoreState) {
      retryForNewerRefresh = true;
      return;
    }
    if (fallbackIndex === null) return;
    const targetIndex = fallbackIndex >= 0 ? fallbackIndex : 0;
    if (targetIndex >= 0) {
      selectedItemIndex.value = targetIndex;
      await nextTick();
      if (groupedModeActive.value) {
        await scrollToGroupedFile(targetIndex);
      } else {
        gridViewRef.value?.scrollToItem(targetIndex);
      }
    }
    pendingFocusedFileId = null;

    selectedFileIds.clear();
    for (const fileId of nextSelectedIds) selectedFileIds.add(fileId);
    for (const file of fileList.value) {
      if (isRealFileItem(file)) file.isSelected = selectedFileIds.has(Number(file.id));
    }
    selectedCount.value = selectedFileIds.size;
    selectedSize.value = !restoreState.refreshSizes && nextSelectedIds.size === restoreState.selectedIds.size
      ? restoreState.selectedSize
      : Array.from(selectedFileIds).reduce(
          (total, fileId) => total + Number(restoreState.selectedSizes.get(fileId) || 0),
          0,
        );
    selectMode.value = true;
    syncSelectionVersions();
    pendingSelectionRestore = null;
  } catch (error) {
    console.error('restoreSelectionAfterFileListRefresh error:', error);
  } finally {
    isRestoringSelection = false;
    if (retryForNewerRefresh && pendingSelectionRestore && fileList.value.length > 0) {
      void restoreSelectionAfterFileListRefresh();
    }
  }
}

function rememberFocusedFileForPresentationRefresh() {
  const fileId = Number(fileList.value[selectedItemIndex.value]?.id || 0);
  pendingFocusedFileId = fileId > 0 ? fileId : null;
}

async function restoreFocusedFileAfterListRefresh() {
  const fileId = pendingFocusedFileId;
  if (!fileId || isRestoringFocusedFile || fileList.value.length === 0) return;

  isRestoringFocusedFile = true;
  const requestId = currentContentRequestId;
  let retryForNewerRefresh = false;
  try {
    const fileIndex = groupedModeActive.value
      ? await resolveGroupedFileIndex(fileId)
      : await getCurrentQueryFilePosition(fileId);
    if (requestId !== currentContentRequestId || pendingFocusedFileId !== fileId) {
      retryForNewerRefresh = true;
      return;
    }
    // `undefined` means the position request failed. Preserve the existing
    // focus and wait for the next list refresh instead of resetting it.
    if (fileIndex === undefined || fileIndex === null) return;
    pendingFocusedFileId = null;
    if (fileIndex < 0) {
      // The refreshed filter no longer contains the focused file. Leave the
      // normal first-item fallback in place rather than retaining a stale index.
      selectedItemIndex.value = totalFileCount.value > 0 ? 0 : -1;
      return;
    }
    selectedItemIndex.value = fileIndex;
    await nextTick();
    if (groupedModeActive.value) {
      await scrollToGroupedFile(fileIndex);
    } else {
      gridViewRef.value?.scrollToItem(fileIndex);
    }
  } catch (error) {
    console.error('restoreFocusedFileAfterListRefresh error:', error);
  } finally {
    isRestoringFocusedFile = false;
    if (retryForNewerRefresh && pendingFocusedFileId && fileList.value.length > 0) {
      void restoreFocusedFileAfterListRefresh();
    }
  }
}

async function waitForGroupedGridLayout() {
  await nextTick();
  if (uiStore.startupContentReady) await new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
  gridViewRef.value?.refreshLayout();
  await nextTick();
}

async function scrollToGroupedFile(fileIndex: number) {
  const rowIndex = getGroupedRowIndexForFileIndex(fileIndex);
  if (rowIndex < 0) return;

  await waitForGroupedGridLayout();
  gridViewRef.value?.scrollToRowIndex(rowIndex);

  if (isGeometryGridStyle.value) {
    await fetchGroupedRowsRange(
      Math.max(0, rowIndex - selectionChunkSize.value),
      rowIndex + selectionChunkSize.value,
    );
    await waitForGroupedGridLayout();
    gridViewRef.value?.scrollToRowIndex(rowIndex);
  }
}

watch([fileList, contentReady], () => {
  if (!contentReady.value) return;
  if (!isFoldersAllQuery()) uiStore.startupContentReady = true;
  if (pendingSelectionRestore) {
    void restoreSelectionAfterFileListRefresh();
  } else if (pendingFocusedFileId && fileList.value.length > 0) {
    void restoreFocusedFileAfterListRefresh();
  }
});

function clearLoadedSelectionFlags() {
  for (const file of fileList.value) {
    if (file) file.isSelected = false;
  }
}

function resetGroupingState() {
  groupedModeActive.value = false;
  groupedRows.value = [];
  totalRowCount.value = 0;
  groupFileIdsCache.clear();
  groupedTimelineGroups.value = [];
  groupSelectedCountMap.value = {};
  groupSelectedSizeMap.value = {};
  groupSelectionLoading.value = {};
  fileIdToGroupId.clear();
  groupMetaMap.clear();
  peopleFileIndexes.clear();
}

function clearContentRows() {
  resetGroupingState();
  fileList.value = [];
}

function createViewBackup() {
  return {
    fileList: [...fileList.value],
    groupedModeActive: groupedModeActive.value,
    groupedRows: [...groupedRows.value],
    totalRowCount: totalRowCount.value,
    groupedTimelineGroups: [...groupedTimelineGroups.value],
    folderGroupRoots: [...folderGroupRoots.value],
    groupMetaEntries: Array.from(groupMetaMap.entries()),
    fileIdToGroupIdEntries: Array.from(fileIdToGroupId.entries()),
    totalFileCount: totalFileCount.value,
    totalFileSize: totalFileSize.value,
    contentTitle: contentTitle.value,
    selectedItemIndex: selectedItemIndex.value,
    scrollPosition: scrollPosition.value,
    timelineData: [...timelineData.value],
    currentQueryParams: { ...currentQueryParams.value },
    currentQuerySource: currentQuerySource.value,
    currentSmartQueryParams: currentSmartQueryParams.value ? { ...currentSmartQueryParams.value } : null,
    currentCollectionId: currentCollectionId.value,
    currentSearchFileIds: [...currentSearchFileIds.value],
    scrollTop: gridViewRef.value ? gridViewRef.value.getScrollTop() : 0,
  };
}

function getActiveCustomSmartAlbum() {
  if (libConfig.smartAlbum.type !== 'custom' || !libConfig.smartAlbum.id) return null;
  return (libConfig.smartAlbums || []).find(
    (item: any) => item.id === libConfig.smartAlbum.id
  ) || null;
}

const isCollectionPane = computed(() => libConfig.activePane === 'collection');

const RANDOM_SORT = 7;
const RANDOM_SEED_MODULUS = 2_147_483_647;

function createRandomSeed() {
  const values = new Uint32Array(1);
  crypto.getRandomValues(values);
  return values[0] % RANDOM_SEED_MODULUS;
}

const activeSmartAlbum = computed(() =>
  !isCollectionPane.value && config.main.sidebarIndex === SIDEBAR.SMART_ALBUM
    ? getActiveCustomSmartAlbum()
    : null,
);

const isRandomSort = computed(() => {
  const sortType = activeSmartAlbum.value
    ? activeSmartAlbum.value.sort?.type ?? config.search.sortType
    : config.search.sortType;
  return Number(sortType) === RANDOM_SORT;
});

// LAP-006: a person's photos by date (opt-in). 0 keeps the usual order.
const PERSON_FACE_SORT_LABELS = ['Usual order', 'Newest first', 'Oldest first'];
const personFaceSortLabel = computed(() => PERSON_FACE_SORT_LABELS[Number(config.settings.personFaceSort || 0)] || PERSON_FACE_SORT_LABELS[0]);
function cyclePersonFaceSort() {
  config.settings.personFaceSort = (Number(config.settings.personFaceSort || 0) + 1) % 3;
}
// A new order only moves tiles within each person's section, so the rows and their heights stay:
// re-read in place (as after a collage), keeping the scroll position and the People rows, instead
// of the full reload that would land the stacked pane back on its Folders list.
watch(() => config.settings.personFaceSort, () => {
  if (!isPersonView.value && !isContinuousLibraryQuery()) return;
  if (nativeGridOn.value) void nativeGridRefresh();
  if (gridViewRef.value) pendingRestoreScrollTop.value = gridViewRef.value.getScrollTop();
  if ((isPeopleAllView.value && isPeopleAllLoaded()) || (isFoldersAllView.value && isFoldersAllLoaded())) pendingKeepPeopleRows = true;
  void updateContent(true);
});

// Browse by date (LAP-049): with no grouping chosen, the Calendar's photos come in date sections
// one step finer than what is selected - All Dates by quarter, a year by month, a quarter by
// month, a month by day; a single day is not split.
const calendarAutoGroupBy = computed(() => {
  const c = libConfig.calendar;
  if (c.year === null || c.year === undefined) return GROUP.QUARTER;
  if (c.month === -1) return GROUP.MONTH;
  if (c.date === -1) return GROUP.DAY;
  return GROUP.NONE;
});

const effectiveGroupBy = computed(() => {
  if (isRandomSort.value) return GROUP.NONE;
  if (!isCollectionPane.value && config.main.sidebarIndex === SIDEBAR.CALENDAR && !Number(config.search.groupBy || 0)) {
    return calendarAutoGroupBy.value;
  }
  const smartAlbum = getActiveCustomSmartAlbum();
  return Number(
    !isCollectionPane.value && config.main.sidebarIndex === SIDEBAR.SMART_ALBUM && smartAlbum
      ? smartAlbum.group?.type ?? config.search.groupBy ?? GROUP.NONE
      : config.search.groupBy ?? GROUP.NONE
  );
});

const isSearchGroupingView = computed(() =>
  config.main.sidebarIndex === SIDEBAR.SEARCH
);

const isSubjectGroupingView = computed(() =>
  config.main.sidebarIndex === SIDEBAR.LIBRARY &&
  libConfig.library.item === LIB_ITEM.SUBJECTS
);

const isGroupingControlAvailable = computed(() =>
  !isFilmstripView.value &&
  !isScanStreamingMode.value &&
  tempViewMode.value === 'none' &&
  (libConfig.activePane === 'collection' || (
    !isSearchGroupingView.value &&
    !isSubjectGroupingView.value
  ))
);

function isGroupingSupportedForCurrentView() {
  return (
    (effectiveGroupBy.value > 0 || isPeopleAllQuery() || isFoldersAllQuery()) &&
    !isFilmstripView.value &&
    !isScanStreamingMode.value &&
    tempViewMode.value === 'none' &&
    currentQuerySource.value !== 'search'
  );
}

function formatFolderGroupLabel(label: string) {
  const folderPath = String(label || '').trim();
  if (!folderPath || folderPath === 'Unknown folder') return folderPath;

  const root = [...folderGroupRoots.value]
    .filter(root => root.path && isWithinRootPath(folderPath, root.path))
    .sort((a, b) => b.path.length - a.path.length)[0];
  if (!root) return folderPath;

  return formatFolderBreadcrumb(folderPath, root.path, root.name || '');
}

function formatDateGroupLabel(groupBy: number, label: string) {
  const rawLabel = String(label || '').trim();

  const timestamp = Number(rawLabel);
  // Local day buckets around the Unix epoch can be negative (for example,
  // 1970-01-01 in a positive-offset timezone), but are still valid dates.
  if (!Number.isFinite(timestamp)) return rawLabel;

  const value = new Date(timestamp * 1000);
  const year = value.getFullYear();
  const month = value.getMonth() + 1;
  const date = value.getDate();
  if (!year || !month || !date) return rawLabel;

  switch (groupBy) {
    case GROUP.DAY:
      return formatDate(year, month, date, localeMsg.value.format.date_long);
    case GROUP.MONTH:
      return formatDate(year, month, 1, localeMsg.value.format.month);
    case GROUP.QUARTER:
      return formatQuarterLabel(year, month);
    case GROUP.YEAR: {
      if (config.main.sidebarIndex === SIDEBAR.LIBRARY && libConfig.library.item === LIB_ITEM.TODAY) {
        const today = new Date();
        return formatDate(year, today.getMonth() + 1, today.getDate(), localeMsg.value.format.date_long);
      }
      return formatDate(year, 1, 1, localeMsg.value.format.year);
    }
    default:
      return rawLabel;
  }
}

// "2025 Q3 (Jul-Sep)": the quarter holding `month` (1-12)
function formatQuarterLabel(year: number, month: number) {
  const q = Math.floor((month - 1) / 3) + 1;
  const short = (m: number) => localeMsg.value.calendar?.months?.[m - 1] || String(m);
  return `${year} Q${q} (${short(q * 3 - 2)}-${short(q * 3)})`;
}

function ratingLabelKey(rating: number) {
  const keyMap: Record<number, string> = {
    5: 'five_stars',
    4: 'four_stars',
    3: 'three_stars',
    2: 'two_stars',
    1: 'one_star',
  };
  return keyMap[rating] || '';
}

function formatRatingGroupLabel(label: string) {
  const rating = Number(label || 0);
  if (rating === RATE.UNRATED) return localeMsg.value.rating.unrated;
  const key = ratingLabelKey(rating);
  return key ? localeMsg.value.rating[key] : label || '';
}

function formatCullingGroupLabel(label: string) {
  switch (Number(label || 0)) {
    case 1:
      return localeMsg.value.culling.picks;
    case 2:
      return localeMsg.value.culling.rejected;
    default:
      return localeMsg.value.culling.unreviewed;
  }
}

function formatGroupLabel(label: string) {
  const unknownGroupLabels: Record<string, string> = {
    'unknown-location': localeMsg.value.search?.unknown_location || 'Unknown location',
    'unknown-camera': localeMsg.value.search?.unknown_camera || 'Unknown camera',
    'unknown-lens': localeMsg.value.search?.unknown_lens || 'Unknown lens',
    'unknown-quarter': 'No date',
  };
  if (unknownGroupLabels[label]) return unknownGroupLabels[label];
  // Folders view sections are labelled with the folder name already.
  if (isFoldersAllQuery()) return label || '';

  const groupBy = Number(effectiveGroupBy.value || 0);
  if (groupBy === GROUP.DAY || groupBy === GROUP.MONTH || groupBy === GROUP.QUARTER || groupBy === GROUP.YEAR) return formatDateGroupLabel(groupBy, label);
  if (groupBy === GROUP.FOLDER) return formatFolderGroupLabel(label);
  if (groupBy === GROUP.RATING) return formatRatingGroupLabel(label);
  if (groupBy === GROUP.CULLING) return formatCullingGroupLabel(label);
  if (groupBy === GROUP.FILE_TYPE) {
    const labels = localeMsg.value.toolbar.filter?.file_type_options || [];
    const fileTypeLabels: Record<string, string> = {
      image: labels[1] || 'Photos',
      raw: labels[2] || 'RAW Files',
      video: labels[3] || 'Videos',
      other: localeMsg.value.toolbar.filter?.file_type_other || 'Other',
    };
    return fileTypeLabels[label] || label || '';
  }
  return label || '';
}

function getGroupingQueryParams() {
  const baseParams = currentQuerySource.value === 'smart' && currentSmartQueryParams.value
    ? currentSmartQueryParams.value
    : currentQueryParams.value;
  const calendarSort = config.main.sidebarIndex === SIDEBAR.LIBRARY && libConfig.library.item === LIB_ITEM.TODAY
    ? DATE_SORT.TAKEN_DESC
    : Number(config.settings.calendarSort || 0);
  return {
    ...baseParams,
    groupBy: effectiveGroupBy.value,
    folderSort: isFoldersAllQuery()
      ? Number((baseParams as any).folderSort ?? FOLDER_VIEW_SORT)
      : Number(config.settings.folderSort || 0),
    calendarSort,
    categorySort: Number(config.settings.categorySort || 0),
  };
}

async function ensureFolderGroupRoots() {
  if (folderGroupRoots.value.length > 0) return;
  try {
    const albums = await getAllAlbums();
    folderGroupRoots.value = Array.isArray(albums)
      ? albums
          .map((album: any) => ({
            path: String(album?.path || ''),
            name: String(album?.name || ''),
          }))
          .filter(album => album.path)
      : [];
  } catch (error) {
    console.error('ensureFolderGroupRoots error:', error);
    folderGroupRoots.value = [];
  }
}

function updateGroupSelectedCount(groupId: string, count: number) {
  groupSelectedCountMap.value[groupId] = Math.max(0, count);
}

function updateGroupSelectedSize(groupId: string, size: number) {
  groupSelectedSizeMap.value[groupId] = Math.max(0, size);
}

function syncSelectionVersions() {
  selectionVersion.value++;
  selectedFilesVersion.value++;
}

function applySelectionDelta(file: any, delta: number) {
  if (!isRealFileItem(file) || delta === 0) return;
  selectedCount.value = Math.max(0, selectedCount.value + delta);
  selectedSize.value = Math.max(0, selectedSize.value + delta * Number(file.size || 0));
  updateGroupSelectedCountForFile(file, delta);
  syncSelectionVersions();
}

function updateGroupSelectedCountForFile(file: any, delta: number) {
  const fileId = Number(file?.id || 0);
  if (!fileId) return;
  const groupId = fileIdToGroupId.get(fileId);
  if (!groupId) return;
  const meta = groupMetaMap.get(groupId);
  const current = Number(groupSelectedCountMap.value[groupId] || 0);
  const maxCount = Number(meta?.count || Number.MAX_SAFE_INTEGER);
  updateGroupSelectedCount(groupId, Math.min(maxCount, Math.max(0, current + delta)));

  const currentSize = Number(groupSelectedSizeMap.value[groupId] || 0);
  const fileSize = Number(file?.size || 0);
  const maxSize = Number(meta?.size || Number.MAX_SAFE_INTEGER);
  updateGroupSelectedSize(groupId, Math.min(maxSize, Math.max(0, currentSize + delta * fileSize)));
}

function resetSelectionSummary() {
  selectedCount.value = 0;
  selectedSize.value = 0;
  selectedFileIds.clear();
  syncSelectionVersions();
}

function recomputeLoadedGroupSelectedCounts() {
  const next: Record<string, number> = {};
  const nextSize: Record<string, number> = {};
  for (const groupId of groupMetaMap.keys()) {
    next[groupId] = 0;
    nextSize[groupId] = 0;
  }

  for (const file of fileList.value) {
    if (!isRealFileItem(file)) continue;
    const fileId = Number(file.id || 0);
    const groupId = fileIdToGroupId.get(fileId);
    if (!groupId) continue;
    if (file.isSelected || selectedFileIds.has(fileId)) {
      const maxCount = Number(groupMetaMap.get(groupId)?.count || Number.MAX_SAFE_INTEGER);
      next[groupId] = Math.min(maxCount, Number(next[groupId] || 0) + 1);
      const maxSize = Number(groupMetaMap.get(groupId)?.size || Number.MAX_SAFE_INTEGER);
      nextSize[groupId] = Math.min(maxSize, Number(nextSize[groupId] || 0) + Number(file.size || 0));
    }
  }

  groupSelectedCountMap.value = next;
  groupSelectedSizeMap.value = nextSize;
}

function normalizeGroupedRowsResult(result: any) {
  const rows = Array.isArray(result) ? result : (Array.isArray(result?.rows) ? result.rows : []);
  const groups = Array.isArray(result?.groups)
    ? result.groups.map((group: any) => ({
        groupId: String(group.group_id ?? group.groupId ?? ''),
        label: formatGroupLabel(group.label ?? ''),
        count: Number(group.count || 0),
        size: Number(group.size || 0),
        rowIndex: Number(group.row_index ?? group.rowIndex ?? 0),
      }))
    : [];
  return {
    rows,
    groups,
    totalItemCount: Number(result?.totalItemCount ?? result?.total_item_count ?? result?.totalFileCount ?? result?.total_count ?? totalFileCount.value ?? 0),
    totalRowCount: Number(result?.total_row_count ?? result?.totalRowCount ?? rows.length),
    totalSize: Number(result?.total_size ?? result?.totalSize ?? totalFileSize.value ?? 0),
  };
}

// The native grid scrolls on its own, so it can show (and be clicked on) rows the page has
// not loaded. Fetch just that file (no thumbnails: the native grid draws its own); by id
// when the grid says which file and section it is (fast), else the grouped row.
async function loadGroupedFileAtIndex(index: number, fileId = 0, personId = 0) {
  if (ensureGroupedFileAtIndex(index)) return true;
  if (fileId > 0) {
    const requestId = currentContentRequestId;
    const [file] = ((await getFilesByIds([fileId])) as any[] | null) || [];
    if (requestId !== currentContentRequestId || !file) return false;
    if (!isRealFileItem(fileList.value[index])) {
      fileList.value[index] = { ...file, ...(isPeopleAllQuery() ? { face_person_id: personId } : {}),
        isSelected: selectedFileIds.has(fileId), rotate: file.rotate || 0 };
    }
    return true;
  }
  // Each section is a header row followed by its items, so section k's first item
  // (file index rowIndex - k) is row rowIndex + 1.
  const groups = groupedTimelineGroups.value;
  const k = groups.findIndex((g: any, i: number) => index >= g.rowIndex - i && index < g.rowIndex - i + g.count);
  if (k < 0) return false;
  const row = index + k + 1;
  const requestId = currentContentRequestId;
  const result = await getCurrentGroupedQueryRows(row, 1);
  if (requestId !== currentContentRequestId || !result) return false;
  if (isPendingFileItem(groupedRows.value[row])) applyGroupedRows(normalizeGroupedRowsResult(result).rows, row);
  return ensureGroupedFileAtIndex(index);
}

function ensureGroupedFileAtIndex(index: number) {
  if (!groupedModeActive.value || isRealFileItem(fileList.value[index])) return true;
  const row = groupedRows.value.find((item: any) =>
    isItemRow(item) && Number(item.file_index) === Number(index)
  );
  const file = row?.file;
  if (!file) return false;

  const fileId = Number(file?.id || 0);
  const existingItem = fileList.value[index];
  fileList.value[index] = {
    ...file,
    ...peopleSectionFields(row),
    isSelected: Boolean(existingItem?.isSelected) || (fileId > 0 && selectedFileIds.has(fileId)),
    rotate: existingItem?.rotate || file.rotate || 0,
    thumbnail: existingItem?.thumbnail || file.thumbnail,
  };
  if (isPeopleAllQuery()) notePeopleFileIndex(fileId, index);
  const groupId = String(row.group_id || '');
  if (groupId && fileId) fileIdToGroupId.set(fileId, groupId);
  if (fileList.value[index]?.isSelected && fileId > 0 && !selectedFileIds.has(fileId)) {
    selectedFileIds.add(fileId);
    applySelectionDelta(fileList.value[index], 1);
  }
  return true;
}

function createGroupHeaderRow(group: any) {
  const groupId = String(group.groupId || '');
  return {
    type: 'group',
    id: `group-row-${groupId}`,
    group_id: groupId,
    label: formatGroupLabel(group.label || ''),
    count: Number(group.count || 0),
    size: Number(group.size || 0),
    ...sectionHeaderFields(group.groupId),
  };
}

// Continuous People view (Picasa): sections are named people, items are (person, file)
// pairs. Each tile carries its section's person, for its face crop and tick / x.
function isPeopleAllQuery() {
  return Boolean((currentQueryParams.value as any)?.peopleAll);
}
// Continuous Folders view (Picasa): sections are folders that hold pictures.
function isFoldersAllQuery() {
  return Boolean((currentQueryParams.value as any)?.foldersAll);
}
function sectionHeaderFields(groupId: string) {
  const personHeader = isPeopleAllQuery() && Number(groupId) > 0;
  return { personHeader, folderHeader: isFoldersAllQuery() && !personHeader };
}
function isContinuousLibraryQuery() {
  return isPeopleAllQuery() && isFoldersAllQuery();
}
function peopleSectionFields(row: any) {
  if (!isPeopleAllQuery()) return {};
  const personId = Number(row?.group_id || 0) || 0;
  if (personId > 0) ensurePersonFaces(personId);
  return { face_person_id: personId };
}

function getGroupedRowIndexForFileIndex(fileIndex: number) {
  if (!groupedModeActive.value || fileIndex < 0) return fileIndex;
  let fileCursor = 0;
  for (const group of groupedTimelineGroups.value) {
    const count = Number(group.count || 0);
    if (fileIndex < fileCursor + count) {
      return Number(group.rowIndex || 0) + 1 + (fileIndex - fileCursor);
    }
    fileCursor += count;
  }
  const row = groupedRows.value.findIndex((item: any) =>
    isItemRow(item) && Number(item.file_index) === Number(fileIndex)
  );
  return row >= 0 ? row : -1;
}

function getGroupedFileIndexForRowIndex(rowIndex: number) {
  if (!groupedModeActive.value || rowIndex < 0) return rowIndex;
  let fileCursor = 0;
  for (const group of groupedTimelineGroups.value) {
    const count = Number(group.count || 0);
    const groupRowIndex = Number(group.rowIndex || 0);
    const firstItemRowIndex = groupRowIndex + 1;
    const nextGroupRowIndex = firstItemRowIndex + count;
    if (rowIndex >= groupRowIndex && rowIndex < nextGroupRowIndex) {
      return count > 0
        ? fileCursor + Math.max(0, rowIndex - firstItemRowIndex)
        : -1;
    }
    fileCursor += count;
  }

  const row = groupedRows.value[rowIndex];
  if (isItemRow(row)) return Number(row.file_index);
  if (isGroupRow(row)) {
    const nextRow = groupedRows.value[rowIndex + 1];
    return isItemRow(nextRow) ? Number(nextRow.file_index) : -1;
  }
  return -1;
}

class CopyIndexError extends Error {}

async function confirmLargeBatch(count: number) {
  if (count <= LARGE_BATCH_CONFIRM_THRESHOLD) return true;
  return ask(
    t('info_panel.large_batch.content', { count: count.toLocaleString() }),
    {
      title: t('info_panel.large_batch.title'),
      kind: 'warning',
      okLabel: t('info_panel.large_batch.ok'),
      cancelLabel: t('msgbox.cancel'),
    },
  );
}

async function runWithConcurrency<T, R>(
  items: T[],
  worker: (item: T) => Promise<R>,
  concurrency = FILE_OPERATION_CONCURRENCY,
): Promise<PromiseSettledResult<R>[]> {
  const results: PromiseSettledResult<R>[] = new Array(items.length);
  let nextIndex = 0;
  const workerCount = Math.min(Math.max(1, concurrency), items.length);

  await Promise.all(Array.from({ length: workerCount }, async () => {
    while (nextIndex < items.length) {
      const index = nextIndex++;
      try {
        results[index] = { status: 'fulfilled', value: await worker(items[index]) };
      } catch (reason) {
        results[index] = { status: 'rejected', reason };
      }
    }
  }));
  return results;
}

async function runWithKeyedConcurrency<T, R>(
  items: T[],
  getKey: (item: T) => string,
  worker: (item: T) => Promise<R>,
  concurrency = FILE_OPERATION_CONCURRENCY,
): Promise<PromiseSettledResult<R>[]> {
  const groups = new Map<string, Array<{ item: T; index: number }>>();
  items.forEach((item, index) => {
    const key = getKey(item);
    const group = groups.get(key);
    if (group) {
      group.push({ item, index });
    } else {
      groups.set(key, [{ item, index }]);
    }
  });

  const results: PromiseSettledResult<R>[] = new Array(items.length);
  await runWithConcurrency(Array.from(groups.values()), async group => {
    for (const { item, index } of group) {
      try {
        results[index] = { status: 'fulfilled', value: await worker(item) };
      } catch (reason) {
        results[index] = { status: 'rejected', reason };
      }
    }
  }, concurrency);
  return results;
}

// quick view
const showQuickView = ref(false);
const quickViewMediaRef = ref<any>(null);
const quickViewZoomFit = ref(true);
const quickViewHoverLeft = ref(false);
const quickViewHoverRight = ref(false);

function handleQuickViewMouseMove(event: MouseEvent) {
  const target = event.currentTarget as HTMLElement | null;
  if (!target) return;
  const rect = target.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return;
  const x = event.clientX - rect.left;
  quickViewHoverLeft.value = x >= 0 && x < rect.width * 0.1;
  quickViewHoverRight.value = x <= rect.width && x > rect.width * 0.9;
}

function handleQuickViewMouseLeave() {
  quickViewHoverLeft.value = false;
  quickViewHoverRight.value = false;
}

function getActivePreviewMode(): 'quick-view' | 'filmstrip' | 'none' {
  if (showQuickView.value) return 'quick-view';
  if (isFilmstripView.value) return 'filmstrip';
  return 'none';
}

function getActivePreviewMediaRef() {
  if (showQuickView.value) return quickViewMediaRef.value;
  if (isFilmstripView.value) return filmStripMediaRef.value;
  return null;
}

function getCurrentPreviewImageSrc() {
  const viewer = getActivePreviewMediaRef();
  return viewer?.getCurrentImageSrc?.() || '';
}

function clearPreviewPreloadCache(filePath?: string) {
  const viewer = getActivePreviewMediaRef();
  viewer?.clearPreloadCache?.(filePath);
}

// film strip view
const filmStripMediaRef = ref<any>(null);
const filmStripZoomFit = ref(true);

function closeQuickPreview() {
  showQuickView.value = false;
  stopSlideShow();
}

function closeFilmstripFullScreen() {
  stopSlideShow();
  void filmStripMediaRef.value?.exitPreviewFullScreen();
}

function setPreviewViewBackground(value: number) {
  config.setViewBackground(value);
  void tauriEmit('settings-viewBackground-changed', config.settings.viewBackground);
}

// toolbar state for MediaViewer
const imageScale = ref(1);
const imageDisplayScale = ref(1);
const imageMinScale = ref(0);
const imageMaxScale = ref(10);
const isSlideShow = ref(false);

function getNextImagePath(index: number): string {
  const target = fileList.value[index + 1];
  return target && !target.isPlaceholder && target.file_type === 1 ? target.file_path : '';
}

// Request ID tracking to prevent race conditions during async content updates
let currentContentRequestId = 0;

const onScale = (event: any) => {
  imageScale.value = event.scale;
  imageDisplayScale.value = event.displayScale ?? event.scale;
  imageMinScale.value = event.minScale;
  imageMaxScale.value = event.maxScale;
};

const videoRef = ref<HTMLVideoElement | null>(null);             // preview video reference

// info panel splitter
const isDraggingInfoPanel = ref(false);
const rightPanelDragStartX = ref(0);
const rightPanelDragStartWidth = ref(0);

// message box
const showRenameMsgbox = ref(false);  // show rename message box
const renamingFileName = ref<{name?: string, ext?: string}>({}); // extract the file name to {name, ext}

const showMoveTo = ref(false);
type FileConflictPolicy = 'skip' | 'keep_both' | 'replace';
const fileConflictDialog = ref({
  show: false,
  name: '',
  destination: '',
  showApplyAll: false,
  allowReplace: true,
});
let fileConflictResolver: ((result: { policy: FileConflictPolicy; applyAll: boolean }) => void) | null = null;
const showTrashMsgbox = ref(false);
const isTrashDeleting = ref(false);
const showTrashFailedMsgbox = ref(false);
const showExternalOpenWarningMsgbox = ref(false);
const showExternalAppsDialog = ref(false);
const pendingExternalOpen = ref<{ paths: string[]; appPath: string } | null>(null);
const permanentDeleteChecked = ref(false);
const deletePermanently = ref(false);
const pendingTrashFailedItems = ref<any[]>([]);
const pendingTrashFailedDedupGroupKey = ref('');
const pendingTrashFailedOtherFailureCount = ref(0);
const dedupReclaimBytes = ref(0);
const dedupTrashGroupKey = ref('');
const dedupDeleteFileIds = ref<number[]>([]);
const dedupBulkFileCount = ref(0);
const dedupPaneRef = ref<InstanceType<typeof DedupPane> | null>(null);
const dedupStatuses = ref<Record<number, 'keep' | 'dup'>>({});
const showCommentMsgbox = ref(false);
const commentInputText = computed(() => {
  if (selectMode.value) {
    const selectedItems = getActionableSelectedItems();
    if (selectedItems.length === 0) return '';
    const firstComment = selectedItems[0]?.comments ?? '';
    return selectedItems.every(item => (item.comments ?? '') === firstComment) ? firstComment : '';
  }
  return fileList.value[selectedItemIndex.value]?.comments ?? '';
});
const errorMessage = ref('');

// Unsaved changes confirmation
const showUnsavedChangesMsgbox = ref(false);
const pendingAction = ref<(() => void) | null>(null);
const fileInfoRef = ref<any>(null);
const isDedupPanelOpen = computed(() => PHOTO_DISCOVERY_ENABLED && config.rightPanel.show && config.rightPanel.mode === 'dedup');
const isInfoPanelOpen = computed(() => config.rightPanel.show && config.rightPanel.mode === 'info');
const rightPanelContent = computed<'selection' | 'dedup' | 'info' | null>(() => {
  if (selectMode.value) return 'selection';
  if (!config.rightPanel.show) return null;
  if (!PHOTO_DISCOVERY_ENABLED && config.rightPanel.mode === 'dedup') return null;
  return config.rightPanel.mode === 'dedup' ? 'dedup' : 'info';
});
const RIGHT_PANEL_MIN_WIDTH = 160; // Keep aligned with left panel minimum width.
const RIGHT_PANEL_ANIMATION_MS = 0;
const activeRightPanelWidth = computed(() => Number(config.rightPanel.width || 360));
const shouldShowRightPanel = computed(() =>
  (config.rightPanel.show && (PHOTO_DISCOVERY_ENABLED || config.rightPanel.mode !== 'dedup')) ||
  (selectMode.value && !keyboardSelectionKeepsPanelClosed.value)
);
const rightPanelMounted = ref(shouldShowRightPanel.value);
const rightPanelVisualVisible = ref(shouldShowRightPanel.value);
const rightPanelLayoutVisible = ref(shouldShowRightPanel.value);
let rightPanelAnimationTimer: ReturnType<typeof setTimeout> | null = null;
let rightPanelAnimationVersion = 0;

async function refreshCenteredGridLayout() {
  gridViewRef.value?.refreshLayout?.();
  await nextTick();
  gridViewRef.value?.centerItem?.(selectedItemIndex.value);
}

async function commitRightPanelLayout(visible: boolean) {
  rightPanelLayoutVisible.value = visible;
  await nextTick();
  await refreshCenteredGridLayout();
}

function clearRightPanelAnimationTimer() {
  if (rightPanelAnimationTimer) {
    clearTimeout(rightPanelAnimationTimer);
    rightPanelAnimationTimer = null;
  }
}

watch(shouldShowRightPanel, async (visible) => {
  clearRightPanelAnimationTimer();
  const animationVersion = ++rightPanelAnimationVersion;

  if (visible) {
    rightPanelMounted.value = true;
    rightPanelLayoutVisible.value = true;
    await nextTick();
    if (animationVersion !== rightPanelAnimationVersion) return;
    rightPanelVisualVisible.value = true;
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        if (animationVersion === rightPanelAnimationVersion) {
          void refreshCenteredGridLayout();
        }
      });
    });
    return;
  }

  rightPanelVisualVisible.value = false;
  rightPanelAnimationTimer = setTimeout(() => {
    if (animationVersion !== rightPanelAnimationVersion) return;
    rightPanelAnimationTimer = null;
    void commitRightPanelLayout(false).then(() => {
      if (animationVersion !== rightPanelAnimationVersion) return;
      rightPanelMounted.value = false;
    });
  }, RIGHT_PANEL_ANIMATION_MS);
});

function getRightPanelMaxWidth() {
  const mainWindowWidth = window.innerWidth;
  return Math.max(RIGHT_PANEL_MIN_WIDTH, Math.floor(mainWindowWidth / 3));
}

function clampRightPanelWidth(width: number) {
  return Math.round(Math.min(Math.max(width, RIGHT_PANEL_MIN_WIDTH), getRightPanelMaxWidth()));
}

function migrateRightPanelWidthToPixels() {
  if (!contentViewDiv.value) return;
  const layoutWidth = contentViewDiv.value.clientWidth;
  if (layoutWidth <= 0) return;

  const rawWidth = Number(config.rightPanel.width || 0);
  if (rawWidth <= 0) {
    config.rightPanel.width = clampRightPanelWidth(layoutWidth * 0.3);
    return;
  }

  // Backward compatibility: old config persisted width in percent (20-80).
  if (rawWidth <= 100) {
    config.rightPanel.width = clampRightPanelWidth((rawWidth / 100) * layoutWidth);
    return;
  }

  config.rightPanel.width = clampRightPanelWidth(rawWidth);
}

function handleWindowResize() {
  config.rightPanel.width = clampRightPanelWidth(Number(config.rightPanel.width || 360));
}

const confirmSave = async () => {
  showUnsavedChangesMsgbox.value = false;
  if (fileInfoRef.value) {
    const success = await fileInfoRef.value.quickSave();
    if (success && pendingAction.value) {
      pendingAction.value();
      pendingAction.value = null;
    }
  }
};

const confirmDiscard = () => {
  showUnsavedChangesMsgbox.value = false;
  // Clear active adjustments in store to "discard" the changes
  uiStore.clearActiveAdjustments();
  if (pendingAction.value) {
    pendingAction.value();
    pendingAction.value = null;
  }
};

const cancelDiscard = () => {
  showUnsavedChangesMsgbox.value = false;
  pendingAction.value = null;
};

// Check if current file has unsaved changes
const hasUnsavedChanges = computed(() => {
  if (!isInfoPanelOpen.value) return false;
  const currentFile = fileList.value[selectedItemIndex.value];
  return uiStore.hasActiveChanges(currentFile);
});

const checkUnsavedChanges = (action: () => void) => {
  if (hasUnsavedChanges.value) {
    pendingAction.value = action;
    showUnsavedChangesMsgbox.value = true;
  } else {
    action();
  }
};

// Open the currently selected file in a new image viewer window (from FileInfo preview click).
function openSelectedInViewer() {
  if (selectedItemIndex.value < 0) return;
  checkUnsavedChanges(() => {
    openImageViewer(selectedItemIndex.value, true);
  });
}

// Open a temporary view filtered by the clicked metadata (camera/lens/location).
// Like "find related photos", the back button returns to the previous view.
function enterMetadataTempView(
  mode: 'camera' | 'lens' | 'location',
  title: string,
  params: Record<string, any>,
) {
  if (tempViewMode.value === 'none') {
    backupState.value = createViewBackup();
  }
  currentThumbRequestId++;
  tempViewMode.value = mode;
  showQuickView.value = false;
  contentTitle.value = title;
  const requestId = ++currentContentRequestId;
  showLoadingContent(requestId);
  scrollPosition.value = 0;
  selectedItemIndex.value = 0;
  if (gridViewRef.value) {
    gridViewRef.value.scrollToPosition(0);
  }
  getFileList(params, requestId);
}

function handleNavigateMetadata(payload: { type: string; [key: string]: any }) {
  switch (payload?.type) {
    case 'camera': {
      const make = payload.make || '';
      const model = payload.model || '';
      enterMetadataTempView('camera', [make, model].filter(Boolean).join(' '), {
        make, model, searchFileType: 0,
      });
      break;
    }
    case 'lens': {
      enterMetadataTempView('lens', payload.lensModel || payload.lensMake || '', {
        lensMake: payload.lensMake || '', lensModel: payload.lensModel || '', searchFileType: 0,
      });
      break;
    }
    case 'location': {
      const title = [payload.name, payload.admin1, payload.cc].filter(Boolean).join(', ');
      enterMetadataTempView('location', title, {
        locationAdmin1: payload.admin1 || '', locationName: payload.name || '', searchFileType: 0,
      });
      break;
    }
  }
}

async function removeFileFromCurrentCollection(index: number) {
  const file = fileList.value[index];
  if (!file || !currentCollectionId.value) return;
  await removeFilesFromCollection(currentCollectionId.value, [file.id]);
  if (groupedModeActive.value) {
    await updateContent(true);
  } else {
    fileList.value.splice(index, 1);
    totalFileCount.value = fileList.value.length;
    totalFileSize.value -= file.size || 0;
    if (selectedItemIndex.value >= fileList.value.length) {
      selectedItemIndex.value = fileList.value.length - 1;
    }
  }
  void tauriEmit('collection-files-dropped', { collectionId: currentCollectionId.value });
  toast.success(t('collection.removed_toast', { count: 1 }));
}

async function removeSelectedFromCollection() {
  if (!selectMode.value || selectedCount.value === 0 || !currentCollectionId.value) return;
  const selectedItems = getActionableSelectedItems();
  const fileIds = selectedItems.map((item: any) => Number(item.id)).filter((id: number) => id > 0);
  if (fileIds.length === 0) return;
  await removeFilesFromCollection(currentCollectionId.value, fileIds);
  if (groupedModeActive.value) {
    await updateContent(true);
  } else {
    const removedIdSet = new Set(fileIds);
    fileList.value = fileList.value.filter(f => !removedIdSet.has(f.id));
    totalFileCount.value = fileList.value.length;
    totalFileSize.value = fileList.value.reduce((total, file) => total + file.size, 0);
    selectedItemIndex.value = fileList.value.length > 0 ? Math.min(selectedItemIndex.value, fileList.value.length - 1) : -1;
    selectedCount.value = Math.max(0, selectedCount.value - fileIds.length);
    selectedSize.value = Math.max(0, selectedSize.value - selectedItems.reduce((total, item) => total + Number(item.size || 0), 0));
  }
  void tauriEmit('collection-files-dropped', { collectionId: currentCollectionId.value });
  toast.success(t('collection.removed_toast', { count: fileIds.length }));
}

const openTrashMsgbox = (reclaimBytes = 0, groupKey = '', fileIds: number[] = []) => {
  if (selectMode.value && selectedCount.value === 0 && fileIds.length === 0) return;
  dedupReclaimBytes.value = Math.max(0, reclaimBytes);
  dedupTrashGroupKey.value = groupKey || '';
  dedupDeleteFileIds.value = Array.isArray(fileIds) ? [...new Set(fileIds)] : [];
  deletePermanently.value = permanentDeleteChecked.value;
  showTrashMsgbox.value = true;
};

const openAllDuplicatesTrashMsgbox = (fileCount: number, reclaimBytes: number) => {
  if (fileCount <= 0) return;
  dedupReclaimBytes.value = Math.max(0, reclaimBytes);
  dedupBulkFileCount.value = fileCount;
  dedupTrashGroupKey.value = 'all';
  dedupDeleteFileIds.value = [];
  deletePermanently.value = false;
  showTrashMsgbox.value = true;
};

const closeTrashMsgbox = () => {
  showTrashMsgbox.value = false;
  dedupReclaimBytes.value = 0;
  dedupTrashGroupKey.value = '';
  dedupDeleteFileIds.value = [];
  dedupBulkFileCount.value = 0;
};

const isDedupBulkTrash = computed(() => dedupBulkFileCount.value > 0);
const isDedupTrash = computed(() => dedupDeleteFileIds.value.length > 0 || isDedupBulkTrash.value);
const rawJpegCompanionDeleteCount = computed(() => {
  if (!config.settings.groupRawJpegPairs) return 0;
  const items = isDedupTrash.value
    ? dedupDeleteFileIds.value.map(id => fileList.value.find(file => Number(file?.id) === Number(id))).filter(Boolean)
    : selectMode.value
      ? getActionableSelectedItems()
      : [fileList.value[selectedItemIndex.value]].filter(Boolean);
  return items.filter((file: any) => file.media_subtype === 'raw_jpeg_pair').length;
});

const trashMsgboxTitle = computed(() => {
  if (deletePermanently.value) {
    return localeMsg.value.msgbox.permanent_delete.title;
  }
  return localeMsg.value.msgbox.move_to_trash.title;
});

const trashMsgboxOkText = computed(() => {
  if (deletePermanently.value) {
    return localeMsg.value.msgbox.permanent_delete.ok;
  }
  return localeMsg.value.msgbox.move_to_trash.ok;
});

const trashMsgboxMessage = computed(() => {
  const deleteCount = isDedupBulkTrash.value
    ? dedupBulkFileCount.value
    : (isDedupTrash.value ? dedupDeleteFileIds.value.length : selectedCount.value);
  const base = isDedupBulkTrash.value
    ? t(
        deletePermanently.value
          ? 'msgbox.permanent_delete.removable_files_content'
          : 'msgbox.move_to_trash.removable_files_content',
        { count: deleteCount.toLocaleString() },
      )
    : deletePermanently.value
    ? ((isDedupTrash.value || selectMode.value)
        ? localeMsg.value.msgbox.permanent_delete.files_content.replace('{count}', deleteCount.toLocaleString())
        : localeMsg.value.msgbox.permanent_delete.file_content.replace('{file}', fileList.value[selectedItemIndex.value]?.name || ''))
    : ((isDedupTrash.value || selectMode.value)
        ? localeMsg.value.msgbox.move_to_trash.files_content.replace('{count}', deleteCount.toLocaleString())
        : localeMsg.value.msgbox.move_to_trash.file_content.replace('{file}', fileList.value[selectedItemIndex.value]?.name || ''));
  const companionNotice = rawJpegCompanionDeleteCount.value > 0
    ? `\n${localeMsg.value.msgbox.move_to_trash.raw_jpeg_companions_content.replace('{count}', rawJpegCompanionDeleteCount.value.toLocaleString())}`
    : '';
  if (dedupReclaimBytes.value <= 0 || !(isDedupTrash.value || selectMode.value)) return `${base}${companionNotice}`;
  return `${base}${companionNotice}\n${localeMsg.value.info_panel.dedup.reclaimable_size}: ${formatFileSize(dedupReclaimBytes.value)}`;
});

const trashFailedMsgboxMessage = computed(() => {
  const deleteCount = pendingTrashFailedItems.value.length > 0
    ? pendingTrashFailedItems.value.length
    : (isDedupTrash.value ? dedupDeleteFileIds.value.length : selectedCount.value);
  if (deleteCount > 1 || isDedupTrash.value || selectMode.value) {
    return localeMsg.value.msgbox.trash_failed.files_content.replace('{count}', deleteCount.toLocaleString());
  }
  return localeMsg.value.msgbox.trash_failed.file_content.replace(
    '{file}',
    pendingTrashFailedItems.value[0]?.name || fileList.value[selectedItemIndex.value]?.name || '',
  );
});

const confirmTrashFailedPermanentDelete = async () => {
  const previousDeletePermanently = deletePermanently.value;
  const previousPermanentDeleteChecked = permanentDeleteChecked.value;
  const retryItems = [...pendingTrashFailedItems.value];
  const retryDedupGroupKey = pendingTrashFailedDedupGroupKey.value;
  showTrashFailedMsgbox.value = false;
  deletePermanently.value = true;
  try {
    if (retryItems.length > 0 && retryDedupGroupKey) {
      dedupTrashGroupKey.value = retryDedupGroupKey;
      dedupDeleteFileIds.value = retryItems.map(item => Number(item.id)).filter(id => id > 0);
    }
    await onTrashFile(retryItems);
  } finally {
    pendingTrashFailedItems.value = [];
    pendingTrashFailedDedupGroupKey.value = '';
    pendingTrashFailedOtherFailureCount.value = 0;
    deletePermanently.value = previousDeletePermanently;
    permanentDeleteChecked.value = previousPermanentDeleteChecked;
  }
};

const getFileItemsByIds = (ids: number[]) => {
  const targetIdSet = new Set(ids.map(id => Number(id)).filter(id => id > 0));
  return fileList.value.filter(file => targetIdSet.has(Number(file?.id)));
};

const cancelTrashFailedMsgbox = () => {
  showTrashFailedMsgbox.value = false;
  pendingTrashFailedItems.value = [];
  pendingTrashFailedDedupGroupKey.value = '';
  pendingTrashFailedOtherFailureCount.value = 0;
  closeTrashMsgbox();
};

// tagging dialog
const showTaggingDialog = ref(false);
const fileIdsToTag = ref<number[]>([]);
const showAddToCollectionDialog = ref(false);
const fileIdsToAddToCollection = ref<number[]>([]);

// grid view
const gridScrollContainerRef = ref<HTMLElement | null>(null);
const gridViewRef = ref<any>(null);

const scrollPosition = ref(0);    // scrollbar position (item index)

const containerHeight = ref(0);   // container height
const containerWidth = ref(0);    // container width
const layoutContentHeight = ref(0); // reported content height from GridView
const layoutVersion = ref(0);     // version to force layout update
let layoutRefreshTimer: ReturnType<typeof setTimeout> | null = null;
const isGeometryGridStyle = computed(() => config.settings.grid.style === 2 || config.settings.grid.style === 3);
const usesGeometryNavigation = computed(() =>
  (groupedModeActive.value && !isFilmstripView.value) ||
  config.settings.grid.style === 2 ||
  (!isFilmstripView.value && config.settings.grid.style === 3)
);

function scheduleLayoutRefresh() {
  if (!isGeometryGridStyle.value) return;
  if (layoutRefreshTimer) return;
  layoutRefreshTimer = setTimeout(() => {
    layoutVersion.value++;
    layoutRefreshTimer = null;
  }, 120);
}
const gap = 8;                    // Gap between items (must match GridView)
const gridSizeProfile = computed(() => thumbnailProfile(config.settings.thumbnailSize));
// Face grids default to the smallest column step; filmstrip keeps its existing size.
const PICASA_FACE_TILE_PX = 145;
const isPersonFaceView = computed(() =>
  (isPersonView.value || isContinuousLibraryQuery()) && config.settings.grid.personFaces !== false && config.settings.grid.style === 0
);
// One thumbnail size for every grid view (Build 37): People, Folders, Calendar, a folder, search...
// share the same column count and size, so switching views never makes the tiles jump. Read the
// People/Folders value first (the one the owner has been zooming), write both.
const activeSizePosition = computed(() => {
  // The filmstrip shows whole photos in People too: use the albums' strip size.
  if (isFilmstripView.value) return config.settings.grid.sizePosition;
  return config.settings.grid.personFaceSizePosition ?? config.settings.grid.sizePosition
    ?? gridSizePositionFromGridSize(PICASA_FACE_TILE_PX, config.settings.thumbnailSize);
});
const savedGridColumns = () => Number(config.settings.grid.personFaceColumns) || Number(config.settings.grid.columns) || 0;
function setSavedSizePosition(position: number) {
  config.settings.grid.personFaceSizePosition = position;
  config.settings.grid.sizePosition = position;
}
const usesColumnGrid = computed(() => config.settings.grid.style === 0 && config.settings.grid.viewMode !== 'filmstrip');
const gridColumnBounds = computed(() => {
  const width = containerWidth.value;
  const profile = gridSizeProfile.value;
  const min = Math.max(1, Math.ceil(width / (profile.maxGridSize + 20)));
  // Picasa at 1184px client width: 62x74 faces, 74px whole-photo long edge.
  const minimumSize = 74;
  return { min, max: Math.max(min, Math.round(width / (minimumSize + 20))) };
});
const activeGridColumns = computed({
  get: () => {
    const saved = savedGridColumns();
    if (containerWidth.value <= 0) return saved || 4;
    const columns = saved || gridColumnBounds.value.max;
    return Math.min(gridColumnBounds.value.max, Math.max(gridColumnBounds.value.min, Math.round(columns)));
  },
  set: (value: number) => {
    const columns = Math.min(gridColumnBounds.value.max, Math.max(gridColumnBounds.value.min, Math.round(value)));
    config.settings.grid.personFaceColumns = columns;
    config.settings.grid.columns = columns;
  },
});
const gridSize = computed(() => usesColumnGrid.value && containerWidth.value > 0
  ? Math.max(1, containerWidth.value / activeGridColumns.value - 20)
  : gridSizeFromPosition(activeSizePosition.value, config.settings.thumbnailSize));
const gridSizePosition = computed({
  get: () => {
    if (!usesColumnGrid.value) return Math.round(normalizeGridSizePosition(activeSizePosition.value) * 100);
    const { min, max } = gridColumnBounds.value;
    return max > min ? Math.round((max - activeGridColumns.value) * 100 / (max - min)) : 0;
  },
  set: (value) => {
    const position = normalizeGridSizePosition(Number(value) / 100);
    if (usesColumnGrid.value) {
      const { min, max } = gridColumnBounds.value;
      // Stored columns remain actual counts, preserving existing tile sizes.
      activeGridColumns.value = max - Math.round(position * (max - min));
      return;
    }
    setSavedSizePosition(position);
  },
});

function setGridSize(value: unknown) {
  if (usesColumnGrid.value) {
    activeGridColumns.value = Math.round(containerWidth.value / (Number(value) + 20));
    return;
  }
  const profile = gridSizeProfile.value;
  const size = Math.min(profile.maxGridSize, Math.max(profile.minGridSize, Number(value) || profile.minGridSize));
  const position = gridSizePositionFromGridSize(size, config.settings.thumbnailSize);
  setSavedSizePosition(position);
}

const itemWidth = computed(() => {
  if (isFilmstripView.value) return gridSize.value + 20;
  if (config.settings.grid.style === 0) {
    return gridSize.value + 20; // size + padding/border/gap(20)
  } else if (config.settings.grid.style === 1) {
    return gridSize.value;
  } else if (isGeometryGridStyle.value) {
    return gridSize.value; // Approximation for geometry layouts
  }
  return 0;
});

const itemSize = computed(() => {
  if (isFilmstripView.value) return gridSize.value + 20;
  if (config.settings.grid.style === 0) {
    let labelHeight = 0
    if (config.settings.grid.labelPrimary > 0 ) labelHeight += 16;      // height of text-sm
    if (config.settings.grid.labelSecondary > 0 ) labelHeight += 16;    // height of text-xs
    return gridSize.value + 20 + labelHeight; // size + padding/border/gap(20) + labels
  } else if (config.settings.grid.style === 1) {
    return itemWidth.value + gap / 2;
  } else if (isGeometryGridStyle.value) {
    return gridSize.value;
  }
  return 0;
});

const columnCount = computed(() => {
  if (usesColumnGrid.value) return activeGridColumns.value;
  if (containerWidth.value <= 0 || itemWidth.value <= 0) return 4;
  return Math.max(1, Math.floor(containerWidth.value / itemWidth.value));
});

const visibleItemCount = computed(() => {
  if (containerHeight.value <= 0 || itemSize.value <= 0) return 20;
  const rows = Math.floor(containerHeight.value / itemSize.value);
  return rows * columnCount.value;
});

const timelineData = ref<any[]>([]);  // timeline markers for scrollbar

// LAP-091 Option A: the Timeline ribbon under the toolbar. Off by default (the layout only changes
// when it is opened). Bars are the view's months, oldest first (get_date_histogram); a click or drag
// on a bar, or a year, jumps there: in Folders to the folder of that month's earliest photo, in
// flat views to the month's first photo (the scrollbar timeline's position, else counted).
const showDateHistogram = ref(false);
const dateHistogram = ref<any[]>([]);
const dateHistogramLoading = ref(false);
const activeHistogramYm = ref('');
const histogramBarsRef = ref<HTMLElement | null>(null);
const MONTHS_SHORT = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
let histogramLensHeldUntil = 0;
let histogramRequestId = 0;
const dateHistogramVisible = computed(() => showDateHistogram.value && !isPersonView.value && !showFilmstripLayout.value
  && !isMapContentVisible.value && !showWelcomeContent.value);
const pad2 = (n: number) => String(n).padStart(2, '0');
// The ribbon's unit (Build 43): months for a view over two years, weeks for over 62 days, else days.
// Calendar's year, quarter or month: the bars cover the whole selected range, empty slots too.
const histogramRange = computed(() => {
  const q: any = currentQueryParams.value || {};
  const s = Number(q.startDate || 0), e = Number(q.endDate || 0);
  return s > 0 && e > s ? { start: new Date(s * 1000), end: new Date((e - 1) * 1000) } : null;
});
// Calendar's year, quarter, month or day (Build 45): the ribbon keeps the whole library's density,
// HISTOGRAM_TARGET_BARS slots edge to edge, as a rolling window centred on the selection - weeks
// around a year or quarter, days around a month or day - its right edge no later than the end of
// the current year (weeks) or month (days) unless the selection itself runs on.
const HISTOGRAM_TARGET_BARS = 220;
const addHistogramSlots = (d: Date, unit: string, n: number) =>
  new Date(d.getFullYear(), d.getMonth(), d.getDate() + n * (unit === 'week' ? 7 : 1));
const histogramSlotStart = (d: Date, unit: string) =>
  new Date(d.getFullYear(), d.getMonth(), d.getDate() - (unit === 'week' ? (d.getDay() + 6) % 7 : 0));
const histogramWindow = computed(() => {
  const r = histogramRange.value;
  if (!r) return null;
  const selStart = r.start, selEnd = new Date(r.end.getTime() + 1000);
  const unit = (selEnd.getTime() - selStart.getTime()) / 86400000 > 62 ? 'week' : 'day';
  const now = new Date();
  const right = Math.max(selEnd.getTime(), (unit === 'week'
    ? new Date(now.getFullYear() + 1, 0, 1) : new Date(now.getFullYear(), now.getMonth() + 1, 1)).getTime());
  let first = addHistogramSlots(histogramSlotStart(new Date((selStart.getTime() + selEnd.getTime()) / 2), unit), unit, -HISTOGRAM_TARGET_BARS / 2);
  if (addHistogramSlots(first, unit, HISTOGRAM_TARGET_BARS).getTime() > right) {
    first = addHistogramSlots(histogramSlotStart(new Date(right - 1), unit), unit, 1 - HISTOGRAM_TARGET_BARS);
  }
  return { unit, first, end: addHistogramSlots(first, unit, HISTOGRAM_TARGET_BARS), selStart, selEnd };
});
// The bar unit: the rolling window's, else what the rows came in.
const histogramUnit = computed(() => histogramWindow.value?.unit || String(dateHistogram.value[0]?.unit || 'month'));
// A local date's slot key in that unit: 'YYYY-MM', or the week's Monday / the day as 'YYYY-MM-DD'.
function histogramKeyOf(d: Date, unit = histogramUnit.value) {
  if (unit === 'month') return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}`;
  const day = unit === 'week' ? new Date(d.getFullYear(), d.getMonth(), d.getDate() - (d.getDay() + 6) % 7) : d;
  return `${day.getFullYear()}-${pad2(day.getMonth() + 1)}-${pad2(day.getDate())}`;
}
// Every slot from the first bar to the last, empty ones too, so the axis runs evenly in time.
const histogramBuckets = computed(() => {
  const rows = dateHistogram.value as any[];
  if (!rows.length) return [];
  const unit = histogramUnit.value;
  const start = (b: any) => new Date(Number(b.year), Number(b.month) - 1, b.unit === 'month' ? 1 : Number(b.day || 1));
  const slotStart = (d: Date) => { const [y, m, dd] = histogramKeyOf(d, unit).split('-').map(Number); return new Date(y, m - 1, dd || 1); };
  // Rows finer than the unit (a year with photos in only a few weeks comes back in days) add up
  // into its slots; oldest first, so each slot keeps its earliest photo.
  const byKey = new Map<string, any>();
  for (const b of rows) {
    const k = histogramKeyOf(start(b), unit);
    const had = byKey.get(k);
    if (had) had.count += Number(b.count || 0);
    else byKey.set(k, { ...b, count: Number(b.count || 0) });
  }
  const win = histogramWindow.value;
  const first = win ? new Date(win.first) : slotStart(start(rows[0]));
  const last = win ? addHistogramSlots(win.end, unit, -1) : start(rows[rows.length - 1]);
  const out: any[] = [];
  for (const d = first; d <= last && out.length < 6000;
    unit === 'month' ? d.setMonth(d.getMonth() + 1) : d.setDate(d.getDate() + (unit === 'week' ? 7 : 1))) {
    const ym = histogramKeyOf(d, unit);
    const b: any = byKey.get(ym);
    // inside the selected Calendar period, or rolling context around it
    const inRange = !win || (d < win.selEnd && addHistogramSlots(d, unit, 1) > win.selStart);
    out.push({ year: d.getFullYear(), month: d.getMonth() + 1, day: d.getDate(), unit, ym, count: Number(b?.count || 0), inRange,
      first_folder_path: b?.first_folder_path ?? null, first_file_id: b?.first_file_id ?? null });
  }
  return out;
});
const histogramMaxCount = computed(() => Math.max(1, ...histogramBuckets.value.map(b => b.count)));
const histogramMaxLog = computed(() => Math.log1p(histogramMaxCount.value));
const activeHistogramIndex = computed(() => histogramBuckets.value.findIndex(b => b.ym === activeHistogramYm.value));
const activeHistogramBucket = computed(() => histogramBuckets.value[activeHistogramIndex.value] || null);
// "Jul 2014", "Week of 7 Jul 2025", "7 Jul 2025"
function histogramBucketName(b: any) {
  if (b.unit === 'month') return `${MONTHS_SHORT[b.month - 1]} ${b.year}`;
  return `${b.unit === 'week' ? 'Week of ' : ''}${b.day} ${MONTHS_SHORT[b.month - 1]} ${b.year}`;
}
const histogramLensLabel = computed(() => {
  const b = activeHistogramBucket.value;
  return b ? `${histogramBucketName(b)} (${b.count.toLocaleString()})` : '';
});
// the pill sits over its bar, kept clear of the ribbon's ends
const histogramLensLeft = computed(() => {
  const n = histogramBuckets.value.length;
  const x = n ? (activeHistogramIndex.value + 0.5) / n * 100 : 50;
  return `${Math.min(94, Math.max(6, x))}%`;
});
// Axis labels at their slots: years over months, months over weeks, days over days (about 14).
// A week's month is its Thursday's (ISO): the week of Mon 30 Dec 2024 belongs to January.
const weekMonth = (b: any) => new Date(b.year, b.month - 1, b.day + 3).getMonth() + 1;
const weekYear = (b: any) => new Date(b.year, b.month - 1, b.day + 3).getFullYear();
// The rolling window's axis: real boundaries only (never a label at slot 0 that only Monday-snapping
// put in the month before). Weeks: quarters, the year on January ("Jan '24", "Apr", ...), Jan and Jul
// only if that is too many. Days: month starts and the 15th ("1 Jan '26", "15 Jan", "1 Feb"), month
// starts only if too many. The first label carries its year too.
function rollingHistogramAxis(buckets: any[], unit: string) {
  const yy = (y: number) => `'${String(y).slice(2)}`;
  let marks: { index: number; label: string; month: number; minor: boolean }[] = [];
  buckets.forEach((b, index) => {
    const prev = buckets[index - 1];
    if (!prev) return;
    if (unit === 'week') {
      const m = weekMonth(b);
      if (weekMonth(prev) !== m && m % 3 === 1) marks.push({ index, month: m, minor: false, label: m === 1 ? `Jan ${yy(weekYear(b))}` : MONTHS_SHORT[m - 1] });
    } else if (b.day === 1 || b.day === 15) {
      marks.push({ index, month: b.month, minor: b.day === 15, label: `${b.day} ${MONTHS_SHORT[b.month - 1]}${b.day === 1 && b.month === 1 ? ` ${yy(b.year)}` : ''}` });
    }
  });
  if (marks.length > 15) marks = unit === 'week' ? marks.filter(m => m.month === 1 || m.month === 7) : marks.filter(m => !m.minor);
  if (marks.length > 15) marks = marks.filter(m => m.month === 1);
  if (marks.length && !marks[0].label.includes("'")) {
    const b = buckets[marks[0].index];
    marks[0] = { ...marks[0], label: `${marks[0].label} ${yy(unit === 'week' ? weekYear(b) : b.year)}` };
  }
  return marks.map(({ index, label }) => ({ index, label }));
}
const histogramAxis = computed(() => {
  const buckets = histogramBuckets.value;
  const unit = histogramUnit.value;
  if (histogramWindow.value) return rollingHistogramAxis(buckets, unit);
  let marks: { index: number; label: string }[] = [];
  buckets.forEach((b, index) => {
    const prev = buckets[index - 1];
    if (unit === 'month' && (!prev || prev.year !== b.year)) marks.push({ index, label: String(b.year) });
    else if (unit === 'week' && (!prev || weekMonth(prev) !== weekMonth(b))) marks.push({ index, label: MONTHS_SHORT[weekMonth(b) - 1] });
    else if (unit === 'day' && (!prev || prev.month !== b.month || [5, 10, 15, 20, 25].includes(b.day)))
      marks.push({ index, label: b.day === 1 || !prev || prev.month !== b.month ? `${b.day} ${MONTHS_SHORT[b.month - 1]}` : String(b.day) });
  });
  const step = Math.max(1, Math.ceil(marks.length / 14));
  if (step > 1) marks = marks.filter((_, i) => i % step === 0 || i === marks.length - 1);
  return marks;
});

async function loadDateHistogram() {
  if (!dateHistogramVisible.value) return;
  const requestId = ++histogramRequestId;
  if (currentQuerySource.value !== 'query' && currentQuerySource.value !== 'search') {
    dateHistogram.value = [];
    dateHistogramLoading.value = false;
    return;
  }
  dateHistogramLoading.value = true;
  try {
    // Calendar: the whole rolling window around the selection, not only the selection
    const win = histogramWindow.value;
    let rows;
    if (currentQuerySource.value === 'search') {
      const timeline = searchTimeline(fileList.value);
      rows = timeline.buckets;
      timelineData.value = timeline.markers;
    } else {
      rows = await getDateHistogram({ ...currentQueryParams.value,
        ...(win ? { startDate: Math.floor(win.first.getTime() / 1000), endDate: Math.floor(win.end.getTime() / 1000) } : {}) });
    }
    if (requestId !== histogramRequestId) return;
    dateHistogram.value = rows || [];
    if (!histogramBuckets.value.some(b => b.ym === activeHistogramYm.value && b.count > 0)) {
      // the selected period's end the grid starts at (rolling window), else the latest bar
      const shown = histogramBuckets.value.filter(b => b.count > 0 && b.inRange);
      activeHistogramYm.value = (win && Number(currentQueryParams.value?.sortOrder ?? 0) !== 1 ? shown[0] : shown[shown.length - 1])?.ym || '';
      syncHistogramLens(lastVisibleRange.start, true);
    }
  } finally {
    if (requestId === histogramRequestId) dateHistogramLoading.value = false;
  }
}

// The lens follows the first photo in view (page grid); a click holds it briefly.
function syncHistogramLens(startIndex: number, force = false) {
  if (!dateHistogramVisible.value || !histogramBuckets.value.length) return;
  if (!force && performance.now() < histogramLensHeldUntil) return;
  const rows = gridRows.value as any[];
  for (let i = Math.max(0, startIndex); i < Math.min(rows.length, startIndex + 40); i++) {
    const row = rows[i];
    const item = currentQuerySource.value === 'search' ? (row?.file || row) : row;
    const t = Number(item?.taken_date || item?.created_at || item?.modified_at || 0);
    if (!item?.id || t <= 0) continue;
    const ym = histogramKeyOf(new Date(t * 1000));
    if (histogramBuckets.value.some(b => b.ym === ym)) activeHistogramYm.value = ym;
    return;
  }
}

// A bar of the rolling window outside the selected Calendar period: the Calendar rolls to its year
// (quarter, month or day, as selected now), and the view and ribbon follow.
function rollCalendarToHistogramBucket(bucket: any) {
  const d = new Date(bucket.year, bucket.month - 1, bucket.day + (bucket.unit === 'week' ? 3 : 0));
  const cal = libConfig.calendar as any;
  if (cal.month === -1 && cal.quarter) Object.assign(cal, { year: d.getFullYear(), quarter: Math.floor(d.getMonth() / 3) + 1 });
  else if (cal.month === -1) cal.year = d.getFullYear();
  else if (cal.date === -1) Object.assign(cal, { year: d.getFullYear(), month: d.getMonth() + 1 });
  else Object.assign(cal, { year: d.getFullYear(), month: d.getMonth() + 1, date: d.getDate() });
}

async function jumpToHistogramBucket(bucket: any) {
  if (!bucket) return;
  activeHistogramYm.value = bucket.ym;
  histogramLensHeldUntil = performance.now() + 1500;
  if (bucket.inRange === false && config.main.sidebarIndex === SIDEBAR.CALENDAR) {
    rollCalendarToHistogramBucket(bucket);
    return;
  }
  if (isFoldersAllView.value) {
    if (bucket.first_folder_path) void scrollToFolderSection(bucket.first_folder_path);
    return;
  }
  // flat and date-sectioned views: the bucket's first photo in the current order (the scrollbar
  // timeline's positions by day, else counted from the bars)
  let fileIndex = -1;
  const from = new Date(bucket.year, bucket.month - 1, bucket.unit === 'month' ? 1 : bucket.day);
  const to = bucket.unit === 'month' ? new Date(bucket.year, bucket.month, 1)
    : new Date(bucket.year, bucket.month - 1, bucket.day + (bucket.unit === 'week' ? 7 : 1));
  const marks = timelineData.value.filter((t: any) => {
    const d = new Date(Number(t.year), Number(t.month) - 1, Number(t.date || 1));
    return bucket.unit === 'month' ? Number(t.year) === bucket.year && Number(t.month) === bucket.month : d >= from && d < to;
  });
  if (marks.length) {
    fileIndex = Math.min(...marks.map((t: any) => Number(t.position || 0)));
  } else if (Number(currentQueryParams.value?.sortType ?? 0) <= 2) {
    const i = histogramBuckets.value.findIndex(b => b.ym === bucket.ym);
    const before = Number(currentQueryParams.value?.sortOrder ?? 0) === 1
      ? histogramBuckets.value.slice(i + 1) : histogramBuckets.value.slice(0, i);
    fileIndex = before.reduce((total, b) => total + b.count, 0);
  }
  if (fileIndex < 0) return;
  // Straight to the row (Build 42): scrollToGroupedFile refreshed the whole grouped layout and
  // fetched 1,000 rows around it first, about a second in Calendar > All Dates. The rows on
  // screen load as they appear. In date sections a bucket that opens its section shows the
  // section's header above it. scrollToRowIndex also moves a placed native grid (Calendar
  // draws through it from Build 43), which paints the new place in one frame.
  let rowIndex = fileIndex;
  if (groupedModeActive.value) {
    rowIndex = getGroupedRowIndexForFileIndex(fileIndex);
    if (rowIndex > 0 && isGroupRow(groupedRows.value[rowIndex - 1])) rowIndex -= 1;
  }
  if (rowIndex < 0) return;
  if (nativeGridOn.value) {
    // The native grid first, on its own: the page grid under it re-renders a whole screen of
    // tiles after a scroll (~150 ms), and the native jump must not wait behind that.
    void nativeGridScrollTo(rowIndex);
    setTimeout(() => gridViewRef.value?.scrollToRowIndex(rowIndex), 0);
    return;
  }
  gridViewRef.value?.scrollToRowIndex(rowIndex);
}

// The lens on the bar of a time (Unix seconds), unless a click holds it.
function setHistogramLensFromTime(seconds: number) {
  if (!dateHistogramVisible.value || !(seconds > 0) || performance.now() < histogramLensHeldUntil) return;
  const ym = histogramKeyOf(new Date(seconds * 1000));
  if (histogramBuckets.value.some(b => b.ym === ym)) activeHistogramYm.value = ym;
}

// A slot (an axis label, or an empty bar under the pointer): its bar, or the nearest one with photos.
function nearestHistogramBucket(index: number) {
  const buckets = histogramBuckets.value;
  for (let k = 0; k < buckets.length; k++) {
    for (const i of [index + k, index - k]) if (buckets[i]?.count > 0) return buckets[i];
  }
  return undefined;
}
function jumpToHistogramSlot(index: number) {
  void jumpToHistogramBucket(nearestHistogramBucket(index));
}

// click, or drag across the bars: each new bar under the pointer jumps once
let histogramScrubYm = '';
function onHistogramPointer(event: PointerEvent) {
  if (event.type === 'pointermove' && !(event.buttons & 1)) return;
  const box = histogramBarsRef.value?.getBoundingClientRect();
  const n = histogramBuckets.value.length;
  if (!box || !n || box.width <= 0) return;
  if (event.type === 'pointerdown') {
    histogramScrubYm = '';
    try { (event.currentTarget as HTMLElement)?.setPointerCapture?.(event.pointerId); } catch { /* a pointer that cannot be captured still clicks */ }
  }
  const i = Math.min(n - 1, Math.max(0, Math.floor((event.clientX - box.left) / box.width * n)));
  const bucket = nearestHistogramBucket(i);
  if (!bucket || bucket.ym === histogramScrubYm) return;
  histogramScrubYm = bucket.ym;
  void jumpToHistogramBucket(bucket);
}
const groupTimelineData = computed(() => {
  if (!groupedModeActive.value) return [];
  if (groupedTimelineGroups.value.length > 0) {
    return groupedTimelineGroups.value.map((group: any) => ({
      label: group.label || '',
      position: Number(group.rowIndex || 0),
    }));
  }
  return groupedRows.value
    .map((row: any, index: number) => isGroupRow(row) && !row.isPlaceholder
      ? {
          label: row.label || '',
          position: index,
        }
      : null)
    .filter(Boolean);
});
const scrollbarTotal = computed(() => groupedModeActive.value ? totalRowCount.value : totalFileCount.value);
const scrollbarPageSize = computed(() => Math.max(1, Math.min(visibleItemCount.value, scrollbarTotal.value || visibleItemCount.value)));
const scrollbarSelectedIndex = computed(() => (
  groupedModeActive.value
    ? getGroupedRowIndexForFileIndex(selectedItemIndex.value)
    : selectedItemIndex.value
));

const toast = useToast();
const shortcutPlatform: ShortcutPlatform = isMac ? 'mac' : (isLinux ? 'linux' : 'windows');
const pendingFolderSyncs = new Map<number, Promise<any>>();
let lastSyncedAlbumFolder = '';
const shortcut = (actionId: ShortcutActionId) => getShortcutLabel(actionId, shortcutPlatform);
const ratingActions: Array<{ actionId: ShortcutActionId; rating: number }> = [
  { actionId: 'meta.rating.clear', rating: 0 },
  { actionId: 'meta.rating.one', rating: 1 },
  { actionId: 'meta.rating.two', rating: 2 },
  { actionId: 'meta.rating.three', rating: 3 },
  { actionId: 'meta.rating.four', rating: 4 },
  { actionId: 'meta.rating.five', rating: 5 },
];
const cullingActions: Array<{ actionId: ShortcutActionId; cullingFlag: number }> = [
  { actionId: 'meta.culling.pick', cullingFlag: 1 },
  { actionId: 'meta.culling.reject', cullingFlag: 2 },
  { actionId: 'meta.culling.unreviewed', cullingFlag: 0 },
];

function getMatchedRating(event: KeyboardEvent) {
  const match = ratingActions.find(({ actionId }) => matchesShortcut(actionId, event, shortcutPlatform));
  return match ? match.rating : null;
}

function getMatchedCulling(event: KeyboardEvent) {
  const match = cullingActions.find(({ actionId }) => matchesShortcut(actionId, event, shortcutPlatform));
  return match ? match.cullingFlag : null;
}

function getMatchedViewBackground(event: KeyboardEvent): number | null {
  const match = VIEW_BACKGROUND_SHORTCUTS.find(({ actionId }) => matchesShortcut(actionId, event, shortcutPlatform));
  return match?.value ?? null;
}

// Drag-drop file import
const isDragOver = ref(false);
const dragOverCount = ref(0);
const showDropWarning = ref(false);
const isContentInternalDrag = ref(false);
const draggedFileIds = ref(new Set<number>());
const isPastingClipboard = ref(false);
const acceptDrops = computed(() =>
  tempViewMode.value === 'none'
  && config.main.sidebarIndex === SIDEBAR.ALBUM
  && libConfig.album.id > 0
);

// DOM drop handler references (Windows/Linux — for cleanup in onBeforeUnmount)
let domDragEnter: ((e: DragEvent) => void) | null = null;
let domDragLeave: ((e: DragEvent) => void) | null = null;
let domDragOver: ((e: DragEvent) => void) | null = null;
let domDragEnd: ((e: DragEvent) => void) | null = null;
let domDrop: ((e: DragEvent) => void) | null = null;
let dragGhost: HTMLElement | null = null;
let dragGhostAction: HTMLElement | null = null;
let pointerDropTarget: HTMLElement | null = null;
let pointerDragUsesSelection = false;
let pointerDragFiles: Array<{
  id: number;
  file_path: string;
  folder_id: number;
  album_id: number;
}> | null = null;
let dragGhostHotspotX = 0;
let dragGhostHotspotY = 0;

function getExternalDropUris(dt: DataTransfer | null) {
  const value = dt?.getData('text/uri-list')
    || dt?.getData('text/x-moz-url')
    || dt?.getData('text/plain')
    || '';
  return value
    .split(/\r?\n/)
    .map(uri => uri.trim())
    .filter(uri => uri.length > 0 && !uri.startsWith('#'));
}

function getExternalHttpDropUrls(uris: string[]) {
  return uris
    .filter(uri => uri.startsWith('http://') || uri.startsWith('https://'));
}

function fileUrlToPath(uri: string) {
  if (!uri.startsWith('file://')) return null;
  try {
    const url = new URL(uri);
    let path = decodeURIComponent(url.pathname);
    if (/^\/[A-Za-z]:\//.test(path)) {
      path = path.slice(1);
    } else if (url.hostname && url.hostname !== 'localhost') {
      path = `//${url.hostname}${path}`;
    }
    return path || null;
  } catch {
    return null;
  }
}

function getExternalFileDropPaths(uris: string[]) {
  return uris
    .map(fileUrlToPath)
    .filter((path): path is string => !!path);
}

function hasExternalDomDrop(event: DragEvent) {
  return hasExternalDragIntent(event)
    || getExternalDropUris(event.dataTransfer).some(uri => fileUrlToPath(uri) || /^https?:\/\//.test(uri));
}

function hasExternalDragIntent(event: DragEvent) {
  if (isContentInternalDrag.value) return false;
  const dt = event.dataTransfer;
  if (!dt) return false;
  const types = Array.from(dt.types || []);
  return dt.files.length > 0
    || types.includes('Files')
    || types.includes('text/uri-list')
    || types.includes('text/x-moz-url');
}

function clearDropOverlay() {
  dragOverCount.value = 0;
  isDragOver.value = false;
}

function isInternalReorderActive() {
  return uiStore.isInputActive('AlbumListDrag')
    || uiStore.isInputActive('CollectionTrayDrag');
}

async function resolveAlbumImportDestination(albumId: number, folderPath?: string) {
  if (albumId <= 0) return null;
  const album = await getAlbum(albumId);
  const destinationPath = folderPath || album?.path;
  if (!destinationPath) return null;

  const folder = await selectFolder(albumId, destinationPath);
  return folder?.id
    ? { albumId, folderId: Number(folder.id), folderPath: String(folder.path) }
    : null;
}

async function resolveCurrentAlbumImportDestination() {
  const albumId = Number(libConfig.album.id || 0);
  if (config.main.sidebarIndex !== SIDEBAR.ALBUM || albumId <= 0) return null;

  const folderPath = !libConfig.album.selected && libConfig.album.folderPath
    ? libConfig.album.folderPath
    : undefined;
  return resolveAlbumImportDestination(albumId, folderPath);
}

async function refreshImportedFiles(albumId: number) {
  await refreshAffectedAlbums([albumId]);
  await refreshLibraryTotalCount();
  await updateContent();
}

async function pasteClipboardImage(target?: { albumId: number; folderPath?: string }) {
  if (isPastingClipboard.value) return;
  if (!target && !acceptDrops.value) {
    showDropWarning.value = true;
    return;
  }

  const destination = target
    ? await resolveAlbumImportDestination(Number(target.albumId || 0), target.folderPath)
    : await resolveCurrentAlbumImportDestination();
  if (!destination) {
    showDropWarning.value = true;
    return;
  }

  isPastingClipboard.value = true;
  try {
    const files = await importClipboard(destination.folderId, destination.folderPath);
    if (!Array.isArray(files) || files.length === 0) {
      toast.warning(t('msgbox.drop_import.no_clipboard_image'));
      return;
    }
    await refreshImportedFiles(destination.albumId);
    toast.success(t('msgbox.drop_import.success', { count: files.length }));
  } catch (error) {
    console.error('Failed to import clipboard image:', error);
    toast.warning(t('msgbox.drop_import.no_clipboard_image'));
  } finally {
    isPastingClipboard.value = false;
  }
}

function removeDragGhost() {
  if (dragGhostAction?.firstElementChild) {
    render(null, dragGhostAction.firstElementChild as HTMLElement);
  }
  dragGhost?.remove();
  dragGhost = null;
  dragGhostAction = null;
  setPointerDropTarget(null);
  document.removeEventListener('pointermove', updateContentDragPosition);
  document.removeEventListener('keydown', updateDragGhostModifier);
  document.removeEventListener('keyup', updateDragGhostModifier);
}

function setPointerDropTarget(target: HTMLElement | null) {
  if (pointerDropTarget === target) return;
  pointerDropTarget?.classList.remove('!bg-primary/10', '!border-primary/60');
  pointerDropTarget = target;
  pointerDropTarget?.classList.add('!bg-primary/10', '!border-primary/60');
}

function isCopyDragModifier(event: Pick<MouseEvent, 'altKey' | 'ctrlKey'>) {
  return isMac ? event.altKey : event.ctrlKey;
}

function updateDragGhostAction(event: Pick<MouseEvent, 'altKey' | 'ctrlKey'>) {
  if (!dragGhostAction) return;
  const copy = isCopyDragModifier(event);
  const showLabel = !!pointerDropTarget;
  const isCollectionDropTarget = !!pointerDropTarget?.dataset.collectionDropId || pointerDropTarget?.dataset.collectionDropNew === 'true';
  const icon = dragGhostAction.firstElementChild as HTMLElement | null;
  const label = dragGhostAction.lastElementChild as HTMLElement | null;
  if (icon) {
    render(createVNode(isCollectionDropTarget || (showLabel && copy) ? IconAdd : IconPrev, {
      class: 'w-4 h-4',
    }), icon);
  }
  if (label) {
    label.textContent = showLabel
      ? (isCollectionDropTarget
        ? t('collection.drop_action')
        : copy
        ? t('info_panel.drag_action.copy')
        : t('info_panel.drag_action.move'))
      : '';
    label.style.display = showLabel ? 'inline' : 'none';
  }
  dragGhostAction.style.padding = showLabel ? '0 9px 0 6px' : '0 5px';
  dragGhostAction.style.gap = showLabel ? '5px' : '0';
  dragGhostAction.style.background = showLabel && (copy || isCollectionDropTarget)
    ? 'var(--color-success)'
    : 'color-mix(in oklab, var(--color-base-300) 94%, transparent)';
  dragGhostAction.style.color = showLabel && (copy || isCollectionDropTarget)
    ? 'var(--color-success-content)'
    : 'var(--color-base-content)';
}

function updateDragGhostModifier(event: KeyboardEvent) {
  updateDragGhostAction(event);
}

function sanitizeDragGhostClone(element: HTMLElement) {
  const clone = element.cloneNode(true) as HTMLElement;
  clone.removeAttribute('id');
  clone.querySelectorAll('[id]').forEach(child => child.removeAttribute('id'));
  clone.querySelectorAll('button, input, [role="button"]').forEach(child => child.remove());
  clone.querySelectorAll('video').forEach(video => {
    video.muted = true;
    video.defaultMuted = true;
    video.volume = 0;
    video.pause();
    video.removeAttribute('autoplay');
  });
  clone.style.pointerEvents = 'none';
  clone.style.margin = '0';
  clone.style.width = `${element.getBoundingClientRect().width}px`;
  clone.style.height = `${element.getBoundingClientRect().height}px`;
  return clone;
}

function createDragGhost(
  draggedElement: HTMLElement,
  draggedFile: any,
  files: any[],
  fileCount = files.length,
  hotspot = { xRatio: 0.5, yRatio: 0.5 },
) {
  removeDragGhost();

  const firstFile = files[0] || draggedFile;
  const firstIndex = fileList.value.findIndex(file => Number(file?.id) === Number(firstFile?.id));
  const renderedFirst = firstIndex >= 0
    ? document.getElementById(`item-${firstIndex}`)
    : null;
  const sourceElement = renderedFirst || draggedElement;
  const front = sanitizeDragGhostClone(sourceElement);

  if (!renderedFirst && firstFile?.thumbnail) {
    const image = front.querySelector('img');
    if (image) image.src = firstFile.thumbnail;
  }

  const sourceRect = sourceElement.getBoundingClientRect();
  const scale = Math.min(1, 200 / Math.max(sourceRect.width, sourceRect.height, 1));
  const width = Math.max(1, Math.round(sourceRect.width * scale));
  const height = Math.max(1, Math.round(sourceRect.height * scale));
  dragGhostHotspotX = width * hotspot.xRatio;
  dragGhostHotspotY = height * hotspot.yRatio;
  const thumbnailElement = sourceElement.querySelector('[data-thumbnail-container]') as HTMLElement | null;
  const computedRadius = Number.parseFloat(
    getComputedStyle(thumbnailElement || sourceElement).borderTopLeftRadius,
  );
  const radius = Math.round((Number.isFinite(computedRadius) ? computedRadius : 8) * scale);
  const clipPath = `inset(0 round ${radius}px)`;
  front.style.width = `${sourceRect.width}px`;
  front.style.height = `${sourceRect.height}px`;
  front.style.transform = `scale(${scale})`;
  front.style.transformOrigin = 'top left';
  front.style.borderRadius = `${radius / scale}px`;
  front.style.overflow = 'hidden';
  front.querySelectorAll('img, video').forEach(media => {
    (media as HTMLElement).style.borderRadius = `${radius / scale}px`;
  });

  const ghost = document.createElement('div');
  ghost.style.position = 'fixed';
  ghost.style.left = '0';
  ghost.style.top = '0';
  ghost.style.width = `${width + (fileCount > 1 ? 12 : 0)}px`;
  ghost.style.height = `${height + (fileCount > 1 ? 12 : 0)}px`;
  ghost.style.pointerEvents = 'none';
  ghost.style.opacity = '0.5';
  ghost.style.zIndex = '2147483647';
  ghost.style.willChange = 'transform';

  if (fileCount > 1) {
    for (const offset of [12, 6]) {
      const layer = document.createElement('div');
      layer.style.position = 'absolute';
      layer.style.inset = `${offset}px 0 0 ${offset}px`;
      layer.style.width = `${width}px`;
      layer.style.height = `${height}px`;
      layer.style.borderRadius = `${radius}px`;
      layer.style.clipPath = clipPath;
      layer.style.background = 'color-mix(in oklab, var(--color-base-200) 92%, transparent)';
      layer.style.border = '1px solid color-mix(in oklab, var(--color-base-content) 25%, transparent)';
      layer.style.boxShadow = '0 4px 12px rgb(0 0 0 / 0.2)';
      ghost.appendChild(layer);
    }
  }

  const frontWrapper = document.createElement('div');
  frontWrapper.style.position = 'absolute';
  frontWrapper.style.left = '0';
  frontWrapper.style.top = '0';
  frontWrapper.style.width = `${width}px`;
  frontWrapper.style.height = `${height}px`;
  frontWrapper.style.overflow = 'hidden';
  frontWrapper.style.borderRadius = `${radius}px`;
  frontWrapper.style.clipPath = clipPath;
  frontWrapper.style.boxShadow = '0 8px 20px rgb(0 0 0 / 0.3)';
  frontWrapper.appendChild(front);
  ghost.appendChild(frontWrapper);

  if (fileCount > 1) {
    const badge = document.createElement('div');
    badge.textContent = fileCount.toLocaleString();
    badge.style.position = 'absolute';
    badge.style.right = '0';
    badge.style.bottom = '0';
    badge.style.minWidth = '24px';
    badge.style.height = '24px';
    badge.style.padding = '0 7px';
    badge.style.display = 'flex';
    badge.style.alignItems = 'center';
    badge.style.justifyContent = 'center';
    badge.style.borderRadius = '9999px';
    badge.style.background = 'var(--color-primary)';
    badge.style.color = 'var(--color-primary-content)';
    badge.style.border = '2px solid var(--color-base-100)';
    badge.style.fontSize = '12px';
    badge.style.fontWeight = '700';
    badge.style.lineHeight = '1';
    badge.style.boxShadow = '0 3px 10px rgb(0 0 0 / 0.35)';
    ghost.appendChild(badge);
  }

  const action = document.createElement('div');
  action.style.position = 'absolute';
  action.style.left = `${width / 2}px`;
  action.style.top = `${height / 2}px`;
  action.style.transform = 'translate(-50%, -50%)';
  action.style.height = '24px';
  action.style.padding = '0 9px 0 6px';
  action.style.display = 'inline-flex';
  action.style.alignItems = 'center';
  action.style.gap = '5px';
  action.style.borderRadius = '9999px';
  action.style.border = '1px solid color-mix(in oklab, var(--color-base-content) 18%, transparent)';
  action.style.fontSize = '12px';
  action.style.fontWeight = '650';
  action.style.lineHeight = '1';
  action.style.whiteSpace = 'nowrap';
  action.style.boxShadow = '0 3px 12px rgb(0 0 0 / 0.3)';
  action.style.backdropFilter = 'blur(8px)';

  const actionIcon = document.createElement('span');
  actionIcon.style.width = '14px';
  actionIcon.style.height = '14px';
  actionIcon.style.display = 'inline-flex';
  actionIcon.style.alignItems = 'center';
  actionIcon.style.justifyContent = 'center';
  actionIcon.style.fontSize = '15px';
  actionIcon.style.fontWeight = '800';

  const actionLabel = document.createElement('span');
  action.append(actionIcon, actionLabel);
  ghost.appendChild(action);

  document.body.appendChild(ghost);
  dragGhost = ghost;
  dragGhostAction = action;
}

function updateContentDragPosition(event: PointerEvent) {
  if (!dragGhost || (event.clientX === 0 && event.clientY === 0)) return;
  dragGhost.style.transform = `translate3d(${Math.round(event.clientX - dragGhostHotspotX)}px, ${Math.round(event.clientY - dragGhostHotspotY)}px, 0)`;
  const elementAtPointer = document.elementFromPoint(event.clientX, event.clientY);
  if (elementAtPointer?.closest('[data-collection-tray-root]') && !config.collectionTray.expanded) {
    config.collectionTray.expanded = true;
    requestAnimationFrame(() => {
      if (dragGhost) {
        setPointerDropTarget(null);
        updateContentDragPosition(event);
      }
    });
  }
  const target = elementAtPointer
    ?.closest('[data-file-drop-path][data-file-drop-album-id], [data-collection-drop-id], [data-collection-drop-new]') as HTMLElement | null;
  setPointerDropTarget(target);
  updateDragGhostAction(event);
}

function markContentInternalDrag({
  event,
  index,
  hotspotXRatio,
  hotspotYRatio,
}: {
  event: PointerEvent;
  index: number;
  hotspotXRatio: number;
  hotspotYRatio: number;
}) {
  const draggedFile = fileList.value[index];
  const fileItem = document.getElementById(`item-${index}`);
  if (!fileItem || !isRealFileItem(draggedFile)) return;
  isContentInternalDrag.value = true;
  const selected = getActionableSelectedItems();
  pointerDragUsesSelection = Boolean(draggedFile.isSelected && selectedCount.value > 0);
  const files = pointerDragUsesSelection && selected.length > 0 ? selected : [draggedFile];
  draggedFileIds.value = new Set(files.map((file: any) => Number(file.id)).filter(id => id > 0));

  pointerDragFiles = files.map((f: any) => ({
    id: f.id,
    file_path: f.file_path,
    folder_id: f.folder_id,
    album_id: f.album_id,
  }));
  createDragGhost(
    fileItem,
    draggedFile,
    files,
    pointerDragUsesSelection ? selectedCount.value : files.length,
    { xRatio: hotspotXRatio, yRatio: hotspotYRatio },
  );
  void tauriEmit('content-items-drag-state', { dragging: true });
  updateContentDragPosition(event);
  document.addEventListener('pointermove', updateContentDragPosition);
  document.addEventListener('keydown', updateDragGhostModifier);
  document.addEventListener('keyup', updateDragGhostModifier);
}

async function clearContentInternalDrag(event?: PointerEvent) {
  const target = pointerDropTarget;
  let files = pointerDragFiles;
  const usesSelection = pointerDragUsesSelection;
  const copy = event ? isCopyDragModifier(event) : false;
  const shouldDrop = event?.type !== 'pointercancel';
  isContentInternalDrag.value = false;
  draggedFileIds.value = new Set();
  pointerDragUsesSelection = false;
  pointerDragFiles = null;
  removeDragGhost();
  void tauriEmit('content-items-drag-state', { dragging: false });

  if (shouldDrop && event && target && files?.length) {
    if (usesSelection) {
      const selectedItems = await getActionableSelectedItemsForAction();
      if (!selectedItems) return;
      files = selectedItems.map((file: any) => ({
        id: file.id,
        file_path: file.file_path,
        folder_id: file.folder_id,
        album_id: file.album_id,
      }));
    }

    const collectionId = target.dataset.collectionDropId;
    const collectionDropNew = target.dataset.collectionDropNew === 'true';
    if (collectionId || collectionDropNew) {
      let targetCollectionId = Number(collectionId || 0);
      if (collectionDropNew) {
        const collection = await createCollection(t('collection.default_name', { index: 1 }));
        targetCollectionId = Number(collection?.id || 0);
      }
      if (targetCollectionId <= 0) return;
      const result = await addFilesToCollection(targetCollectionId, files.map((file: any) => Number(file.id)).filter((id: number) => id > 0));
      if (result) {
        const added = Number(result.added || 0);
        const skipped = Number(result.skipped || 0);
        if (added > 0) {
          toast.success(t('collection.added_toast', { count: added }));
        }
        if (skipped > 0) {
          toast.info(t('collection.already_exists_toast', { count: skipped }));
        }
        const addedFileIds = new Set(files.map((file: any) => Number(file.id)).filter((id: number) => id > 0));
        for (const file of fileList.value) {
          if (addedFileIds.has(Number(file?.id))) {
            file.has_collections = true;
            file.collectionVersion = Number(file.collectionVersion || 0) + 1;
          }
        }
      }
      await tauriEmit('collection-files-dropped', {
        collectionId: targetCollectionId,
        count: Number(result?.added || 0),
        fileIds: files.map((file: any) => file.id),
      });
      if (libConfig.activePane === 'collection' && Number(libConfig.collection.selectedId || 0) === targetCollectionId) {
        await updateContent(true);
      }
      return;
    }

    if (!await confirmLargeBatch(files.length)) return;

    const destPath = String(target.dataset.fileDropPath || '');
    const albumId = Number(target.dataset.fileDropAlbumId || 0);
    const selected = destPath && albumId > 0 ? await selectFolder(albumId, destPath) : null;
    if (selected?.id) {
      let done = 0;
      let indexFailureCount = 0;
      const affectedAlbumIds = new Set<number>([albumId]);
      for (const file of files) {
        if (!copy && file.folder_id === selected.id) continue;
        if (copy) {
          const copiedPath = await copyFile(file.file_path, destPath);
          if (copiedPath) {
            if (await addFileToDb(selected.id, copiedPath)) {
              done++;
            } else {
              indexFailureCount++;
            }
          }
        } else {
          const movedPath = await moveFile(file.id, file.file_path, selected.id, destPath);
          if (movedPath) {
            done++;
            affectedAlbumIds.add(Number(file.album_id || 0));
          }
        }
      }
      if (done > 0) {
        await refreshAffectedAlbums(Array.from(affectedAlbumIds));
        await refreshLibraryTotalCount();
        await tauriEmit('refresh-content');
      }
      if (indexFailureCount > 0) {
        toast.error(t('msgbox.copy_to_folder.index_error', {
          count: indexFailureCount.toLocaleString(),
        }));
      }
    }
  }
}

const isProcessing = ref(false);  // show processing status
const isLoading = ref(false);     // show loading status in GridView (for empty file list)
const imageSearchError = ref(false);
const imageSearchLanguageUnsupported = ref(false);
const hasLoadedInitialResult = ref(false); // avoid showing "No files found" before first real result returns
const contentCountIsAuthoritative = ref(false);
const dedupSourceVersion = ref(0);

// Store current query params for virtual scrolling
const currentQueryParams = ref({
  searchFileType: 0,
  sortType: 0,
  sortOrder: 0,
  randomSeed: 0,
  searchFileName: "",
  searchAllSubfolders: "",
  searchFolder: "",
  startDate: 0,
  endDate: 0,
  calendarSort: 0,
  folderSort: 0,
  categorySort: 0,
  make: "",
  model: "",
  lensMake: "",
  lensModel: "",
  locationAdmin1: "",
  locationName: "",
  isFavorite: false,
  rating: -1,
  cullingFlag: -1,
  tagId: 0,
  tagGroupId: 0,
  personId: 0,
  showHidden: false,
});
const currentQuerySource = ref<'query' | 'smart' | 'collection' | 'search'>('query');
// LAP-091: the Timeline ribbon re-reads its months when the view's query changes (after both refs exist)
watch([dateHistogramVisible, () => JSON.stringify(currentQueryParams.value), currentQuerySource], () => {
  if (dateHistogramVisible.value) void loadDateHistogram();
});
const isMapView = computed(() => config.settings.grid.viewMode === 'map');
const isGridLayoutView = computed(() => config.settings.grid.viewMode === 'grid');
const isFilmstripView = computed(() => config.settings.grid.viewMode === 'filmstrip');

function handleFilmstripWheel(event: WheelEvent) {
  if (!showFilmstripLayout.value || event.ctrlKey || !event.deltaY) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  performNavigate(event.deltaY > 0 ? 'next' : 'prev');
}
const isMapVisible = computed(() => isMapView.value && !showQuickView.value && tempViewMode.value !== 'map');
const mapViewMounted = ref(isMapView.value);
const mapTempViewState = ref<{ lat: number; lon: number; zoom: number } | null>(null);
const currentSmartQueryParams = ref<any | null>(null);
const currentCollectionId = ref<number | null>(null);
const currentSearchFileIds = ref<number[]>([]);
watch(currentSearchFileIds, () => {
  if (dateHistogramVisible.value && currentQuerySource.value === 'search') void loadDateHistogram();
});
const mapQueryParams = computed(() => (
  currentQuerySource.value === 'smart' && currentSmartQueryParams.value
    ? currentSmartQueryParams.value
    : currentQueryParams.value
));
const dedupSmartFileIds = ref<number[] | null>(null);
watch(isMapView, (active) => {
  if (active) mapViewMounted.value = true;
});

function passesAlbumFilters(file: any) {
  // Direct ID lookups also carry visibility computed from the owning album.
  return file?.album_visible !== false;
}

type SaveAsContext = {
  folderId?: number;
  collectionId?: number;
  tagId?: number;
};

// Capture this when opening the editor: the user can navigate elsewhere before saving.
// The editor window is reused, so contexts must remain tied to their source file.
const imageEditorSaveAsContexts = new Map<number, SaveAsContext | null>();

const getCurrentSaveAsContext = (file: any): SaveAsContext | null => {
  const folderId = Number(file?.folder_id || 0);
  const context: SaveAsContext = folderId > 0 ? { folderId } : {};
  const collectionId = Number(currentCollectionId.value || 0);
  if (currentQuerySource.value === 'collection' && collectionId > 0) {
    return { ...context, collectionId };
  }

  const tagId = Number(currentQueryParams.value.tagId || 0);
  if (currentQuerySource.value === 'query' && tagId > 0) {
    return { ...context, tagId };
  }

  return Object.keys(context).length > 0 ? context : null;
};

const scanStreamRequestInFlight = ref(false);
const scanStreamPullPending = ref(false);
const scanStreamAlbumId = ref<number | null>(null);
let scanStreamFlushTimer: ReturnType<typeof setTimeout> | null = null;
const scanStreamQueuedAlbumId = ref<number | null>(null);
const scanStreamQueuedIndexed = ref(0);
let scanVisiblePrefetchTimer: ReturnType<typeof setTimeout> | null = null;
const scanVisiblePrefetchStart = ref(0);
const scanVisiblePrefetchEnd = ref(0);
const pendingRestoreScrollTop = ref<number | null>(null);
let pendingRestorePersonAnchor: { personId: number; offset: number } | null = null;
let pendingKeepPeopleRows = false;
const pendingRestackPersonIds = new Set<string>();
let personRestackTimer: ReturnType<typeof setTimeout> | undefined;

const isFilmstripVertical = computed(() => isFilmstripView.value && config.settings.grid.previewPosition >= 2);

const libraryChecked = ref(false);

watch(() => props.libraryEmpty, () => {
  libraryChecked.value = true;
}, { immediate: true });

watch(contentReady, (ready) => {
  if (!ready) return;
  contentQueryRefreshPending = false;
  if (!contentCountIsAuthoritative.value || tempViewMode.value !== 'none') return;
  commitRequestedSidebarCount(totalFileCount.value);
});

function updateCount(owner: any, itemId: string | number, count: number) {
  owner.counts = {
    ...(owner.counts || {}),
    [String(itemId)]: Math.max(0, Number(count || 0)),
  };
}

function matchesRequestedSidebarCount(request: any) {
  switch (request?.source) {
    case 'library':
      return config.main.sidebarIndex === SIDEBAR.LIBRARY
        && libConfig.activePane === 'main'
        && libConfig.library.item === request.item
        && (request.item !== LIB_ITEM.RATINGS || Number(libConfig.rating.item) === Number(request.rating))
        && (request.item !== LIB_ITEM.CULLING || libConfig.culling.item === request.cullingItem)
        && (request.item !== LIB_ITEM.SUBJECTS || libConfig.library.smartId === request.smartId);
    case 'album':
      // The Folders view's total is not one album's or folder's count.
      return config.main.sidebarIndex === SIDEBAR.ALBUM
        && libConfig.activePane === 'main'
        && !isFoldersAllQuery()
        && libConfig.album.selected
        && Number(libConfig.album.id) === Number(request.id);
    case 'album-folder':
      return config.main.sidebarIndex === SIDEBAR.ALBUM
        && libConfig.activePane === 'main'
        && !isFoldersAllQuery()
        && !libConfig.album.selected
        && libConfig.album.folderPath === request.path;
    case 'collection':
      return libConfig.activePane === 'collection'
        && Number(libConfig.collection.selectedId) === Number(request.id);
    case 'tag':
      return config.main.sidebarIndex === SIDEBAR.TAG && Number(libConfig.tag.id) === Number(request.id);
    case 'smart-album':
      return config.main.sidebarIndex === SIDEBAR.SMART_ALBUM
        && libConfig.smartAlbum.type === 'custom'
        && String(libConfig.smartAlbum.id) === String(request.id);
    case 'search':
      return config.main.sidebarIndex === SIDEBAR.SEARCH && libConfig.search.searchText === request.text;
    default:
      return false;
  }
}

function commitRequestedSidebarCount(count: number, request = uiStore.countUpdateRequest) {
  if (!request || uiStore.countUpdateRequest !== request) return;
  if (!matchesRequestedSidebarCount(request)) {
    uiStore.clearCountUpdateRequest();
    return;
  }

  switch (request.source) {
    case 'library': {
      const library = libConfig.library as any;
      if (request.item === LIB_ITEM.SUBJECTS) {
        library.subjectCounts = {
          ...(library.subjectCounts || {}),
          [String(request.smartId)]: Math.max(0, Number(count || 0)),
        };
      } else {
        const cachedValues = library.counts || {};
        const defaults = createEmptyLibraryCounts();
        const values = {
          ...defaults,
          ...cachedValues,
          ratings: { ...defaults.ratings, ...(cachedValues.ratings || {}) },
          culling: { ...defaults.culling, ...(cachedValues.culling || {}) },
        };
        if (request.item === LIB_ITEM.ALL) values.all = count;
        else if (request.item === LIB_ITEM.FAV) values.favorite = count;
        else if (request.item === LIB_ITEM.TODAY) values.today = count;
        else if (request.item === LIB_ITEM.RATINGS) {
          if (Number(request.rating) === RATE.ALL) values.rated = count;
          else if (Number(request.rating) === RATE.UNRATED) values.unrated = count;
          else values.ratings = { ...(values.ratings || {}), [Number(request.rating)]: count };
        } else if (request.item === LIB_ITEM.CULLING) {
          values.culling = { ...(values.culling || {}), [String(request.cullingItem)]: count };
        }
        library.counts = values;
      }
      break;
    }
    case 'album':
      updateCount(libConfig.album, request.id, count);
      break;
    case 'album-folder':
      setFolderFileCount(request.path, Math.max(0, Number(count || 0)));
      break;
    case 'collection':
      updateCount(libConfig.collection, request.id, count);
      break;
    case 'tag':
      updateCount(libConfig.tag, request.id, count);
      break;
    case 'smart-album': {
      const albums = [...(libConfig.smartAlbums || [])];
      const index = albums.findIndex((album: any) => String(album.id) === String(request.id));
      if (index >= 0) {
        albums[index] = {
          ...albums[index],
          count: Math.max(0, Number(count || 0)),
        };
        libConfig.smartAlbums = albums;
      }
      break;
    }
    case 'search': {
      const history = [...(libConfig.search.searchHistory || [])] as any[];
      const index = history.findIndex((item: any) => (typeof item === 'string' ? item : item?.text) === request.text);
      if (index >= 0) {
        const item = history[index];
        history[index] = {
          ...(typeof item === 'string' ? { text: item } : item),
          count: Math.max(0, Number(count || 0)),
        };
        libConfig.search.searchHistory = history;
      }
      break;
    }
  }
  uiStore.clearCountUpdateRequest();
}

const showWelcomeContent = computed(() => props.libraryEmpty && libraryChecked.value);
const hasConfirmedEmptyContent = computed(() => (
  contentReady.value
  && !isLoading.value
  && totalFileCount.value === 0
));
const showFilmstripLayout = computed(() => (
  isFilmstripView.value
  && !showWelcomeContent.value
  && !hasConfirmedEmptyContent.value
));
const isMapContentVisible = computed(() => isMapVisible.value && !showWelcomeContent.value);

const gridViewLayoutClass = computed(() => {
  const pos = config.settings.grid.previewPosition || 0;
  if (pos === 0) return 'flex-col';
  if (pos === 1) return 'flex-col-reverse';
  if (pos === 2) return 'flex-row';
  if (pos === 3) return 'flex-row-reverse';
  return 'flex-col';
});

// ai image search params
const currentImageSearchParams = ref({
  searchText: "",
  fileId: 0,
  threshold: 0,
});

function showEmptyContent(requestId: number) {
  if (requestId !== currentContentRequestId) return;
  clearSelectionForFileListUpdate();
  clearContentRows();
  currentSearchFileIds.value = [];
  totalFileCount.value = 0;
  totalFileSize.value = 0;
  contentCountIsAuthoritative.value = true;
  timelineData.value = [];
  lastVisibleRange = { start: -1, end: -1 };
  visibleRangeSeqId++;
  markDedupSourceUpdated(requestId);
  openImageViewer(0, false, true);
  isLoading.value = false;
  hasLoadedInitialResult.value = true;
  contentReady.value = true;
}

function showLoadingContent(requestId: number) {
  if (requestId !== currentContentRequestId) return;
  clearSelectionForFileListUpdate();
  clearContentRows();
  totalFileCount.value = 0;
  totalFileSize.value = 0;
  contentCountIsAuthoritative.value = false;
  timelineData.value = [];
  isLoading.value = true;
  contentReady.value = false;
}

// Similar Search Mode State
const tempViewMode = ref<'none' | 'similar' | 'album' | 'person' | 'camera' | 'lens' | 'location' | 'map'>('none');
const isAlbumThumbnailView = computed(() => !isFilmstripView.value && (
  isContinuousLibraryQuery() || tempViewMode.value === 'album' || (tempViewMode.value === 'none' && (
    config.main.sidebarIndex === SIDEBAR.ALBUM || config.main.sidebarIndex === SIDEBAR.SMART_ALBUM || isCollectionPane.value
  ))
));
// Person view (sidebar People or a person opened from a photo's info pane):
// load that person's face boxes so thumbnails can crop to the face.
const isPersonView = computed(() =>
  (config.main.sidebarIndex === SIDEBAR.PERSON || tempViewMode.value === 'person')
  && !!libConfig.person.id
);
// Picasa People view: the sidebar's People shows every named person in one continuous
// list, a section each. Unnamed "Person N" groups, a person opened from a photo's info
// pane, and the suggestions-only / ignored lists keep the single-person view.
const isPeopleAllView = computed(() =>
  config.main.sidebarIndex === SIDEBAR.PERSON
  && tempViewMode.value === 'none'
  && !!libConfig.person.id
  && libConfig.person.id > 0
  && (isNamedPersonName(libConfig.person.name) || config.leftStack.unnamedCollapsed === false)
  && !personFaces.reviewMode
  && !personFaces.ignoredMode
  && !isFilmstripView.value
);
// The loaded list is the People view (sections are known, rows are lazy).
const isPeopleAllLoaded = () => groupedModeActive.value && isPeopleAllQuery();
const peopleSectionOf = (personId: number | null | undefined) =>
  groupedTimelineGroups.value.find((group: any) => Number(group.groupId) === Number(personId || 0));
const pinnedPeopleScrollTop = ref(0);
// The section at the top of the native grid, as it reports while scrolling (the page's own
// grid sits hidden underneath and does not scroll then).
const nativeTopSection = ref<any>(null);
const folderViewportPosition = ref<any>(null);
const activeFolderViewportPosition = computed(() => config.main.sidebarIndex === SIDEBAR.ALBUM
  && libConfig.activePane === 'main' ? folderViewportPosition.value : null);
const folderViewportRowIndex = computed(() => {
  const position = activeFolderViewportPosition.value;
  const group = position && groupedTimelineGroups.value.find((g: any) => String(g.groupId) === position.folderPath);
  return group ? Number(group.rowIndex) + (position.itemIndex === null ? 0 : 1 + position.itemIndex) : nativeTopSection.value?.rowIndex;
});

function normalizeFolderPosition(value: any) {
  if (!value || typeof value.folderPath !== 'string' || !value.folderPath || Number(value.folderPath)) return null;
  return {
    folderPath: value.folderPath,
    fileId: Number(value.fileId) > 0 ? Number(value.fileId) : null,
    selectedFileId: Number(value.selectedFileId) > 0 ? Number(value.selectedFileId) : null,
    itemIndex: value.itemIndex === null || value.itemIndex === undefined ? null : Math.max(0, Math.floor(Number(value.itemIndex) || 0)),
    within: Math.max(0, Math.min(1, Number(value.within) || 0)),
  };
}

function resolveFolderPosition(value: any, ids: number[]) {
  const position = normalizeFolderPosition(value);
  if (!position) return null;
  if (!ids.length) return { ...position, fileId: null, itemIndex: null, within: 0 };
  if (position.itemIndex === null && !position.fileId) return position;
  const found = position.fileId ? ids.indexOf(position.fileId) : -1;
  const itemIndex = found >= 0 ? found : Math.min(position.itemIndex ?? 0, ids.length - 1);
  return { ...position, itemIndex, fileId: ids[itemIndex] };
}

let pendingFolderPosition: any = null;
let folderPositionTimer: ReturnType<typeof setTimeout> | null = null;
let folderPositionFlush: Promise<void> | null = null;
function rememberFolderPosition(value: any) {
  if (!uiStore.startupContentReady || config.main.sidebarIndex !== SIDEBAR.ALBUM
    || libConfig.activePane !== 'main' || !isFoldersAllQuery()) return;
  const position = normalizeFolderPosition(value);
  const group = position && groupedTimelineGroups.value.find((g: any) => String(g.groupId) === position.folderPath);
  if (!group) return;
  const selectedRow = getGroupedRowIndexForFileIndex(selectedItemIndex.value);
  position.selectedFileId = selectedRow > Number(group.rowIndex) && selectedRow <= Number(group.rowIndex) + Number(group.count)
    ? Number(fileList.value[selectedItemIndex.value]?.id || 0) || null : null;
  pendingFolderPosition = { position, libraryId: libConfig._libraryId,
    params: { ...getGroupingQueryParams() }, rowIndex: Number(group.rowIndex) };
  if (folderPositionTimer) clearTimeout(folderPositionTimer);
  folderPositionTimer = setTimeout(() => { void flushFolderPosition(); }, 250);
}

async function flushFolderPosition() {
  if (folderPositionTimer) clearTimeout(folderPositionTimer);
  folderPositionTimer = null;
  if (folderPositionFlush) {
    await folderPositionFlush;
    if (pendingFolderPosition) await flushFolderPosition();
    return;
  }
  const pending = pendingFolderPosition;
  pendingFolderPosition = null;
  if (!pending || pending.libraryId !== libConfig._libraryId) return;
  folderPositionFlush = (async () => {
    const position = pending.position;
    if (!position.fileId && position.itemIndex !== null) {
      try {
        const result: any = await getGroupedQueryRows(pending.params, pending.rowIndex + 1 + position.itemIndex, 1);
        const row = result?.rows?.[0];
        if (String(row?.group_id ?? row?.groupId) === position.folderPath && Number(row?.file?.id) > 0) position.fileId = Number(row.file.id);
      } catch (error) { console.error('Failed to resolve Folders viewport photo:', error); }
    }
    if (pending.libraryId === libConfig._libraryId && !pendingFolderPosition) libConfig.album.position = position;
  })();
  try { await folderPositionFlush; } finally { folderPositionFlush = null; }
  if (pendingFolderPosition) await flushFolderPosition();
}
onMounted(() => { uiStore.flushFolderPosition = flushFolderPosition; });
watch(() => libConfig.album.activateTick, () => {
  if (!uiStore.startupContentReady) return;
  if (folderPositionTimer) clearTimeout(folderPositionTimer);
  pendingFolderPosition = null;
  libConfig.album.position = null;
  folderViewportPosition.value = null;
});
onBeforeUnmount(() => {
  void flushFolderPosition();
  if (uiStore.flushFolderPosition === flushFolderPosition) uiStore.flushFolderPosition = null;
});
const pinnedPersonSection = computed(() => {
  if (!isPeopleAllView.value || !isPeopleAllLoaded()) return null;
  // With the native grid on, the name bar (and its Confirm all) stays pinned for the person
  // the native grid shows at its top; photos scroll past underneath it (LAP-064).
  if (nativeGridOn.value) {
    return nativeTopSection.value
      ?? groupedTimelineGroups.value.find((g: any) => Number(g.groupId) === Number(libConfig.person.id))
      ?? null;
  }
  // Layout changes and scrolls both change the section under the pinned header.
  void layoutVersion.value;
  let section = groupedTimelineGroups.value[0];
  for (const group of groupedTimelineGroups.value) {
    const top = gridViewRef.value?.getRowTop(Number(group.rowIndex));
    if (typeof top !== 'number' || top < 0 || top > pinnedPeopleScrollTop.value + 8) break;
    section = group;
  }
  return section;
});
// The pinned bar shows the person's pending suggestions and Confirm all once their faces are
// loaded; with the native grid the page does not load rows as it scrolls, so load them here.
watch(() => Number(pinnedPersonSection.value?.groupId || 0), (personId) => {
  if (nativeGridOn.value && personId > 0) ensurePersonFaces(personId);
});
// A person change that only moves within the loaded People view (sidebar click or
// scrolling): no reload.
const isPeopleViewMove = (personId: number | null | undefined) =>
  isPeopleAllView.value && isPeopleAllLoaded() && !!peopleSectionOf(personId);
let peopleAllSession = false;
// Person id set by scrolling (the sidebar follows the grid), so it is not scrolled to.
let peopleScrollSyncId = 0;
let peopleSyncPausedUntil = 0;
watch(
  () => [isPersonView.value, libConfig.person.id],
   () => { void loadPersonFaces(isPersonView.value ? libConfig.person.id : null, isPeopleAllView.value || isContinuousLibraryQuery()); },
  { immediate: true },
);
watch(() => [config.main.sidebarIndex, tempViewMode.value], () => {
  if ((!isContinuousLibraryQuery() && config.main.sidebarIndex !== SIDEBAR.PERSON) || tempViewMode.value !== 'none') peopleAllSession = false;
});
const personSuggestionCount = computed(() =>
  isPersonView.value && personFaces.personId === libConfig.person.id ? personFaces.suggestions.size : 0
);

// Each jump to a person supersedes any earlier one still waiting for the layout; two in
// flight used to set the selected person back and forth, each starting the other again
// (LAP-064: People flickering between two people for seconds).
let personScrollGeneration = 0;
async function scrollToPersonSection(personId: number | null | undefined, itemOffset = -1) {
  const section = peopleSectionOf(personId);
  if (!section) return false;
  const generation = ++personScrollGeneration;
  peopleScrollSyncId = Number(personId);
  const requestId = currentContentRequestId;
  // The jump reports the section it lands on at once; ignore reports until it has settled.
  peopleSyncPausedUntil = performance.now() + 500;
  const rowIndex = Number(section.rowIndex || 0) + (itemOffset < 0 ? 0 : 1 + itemOffset);
  // The native grid has its own layout: jump at once, without waiting for the page's.
  // (A jump does not report its section; the pinned name bar follows it here.)
  if (nativeGridOn.value) {
    nativeTopSection.value = section;
    await nativeGridReady;
    if (generation !== personScrollGeneration || requestId !== currentContentRequestId) return false;
    await nativeGridScrollTo(rowIndex);
  }
  await waitForGroupedGridLayout();
  if (generation !== personScrollGeneration) return false;
  if (requestId !== currentContentRequestId || libConfig.person.id === -1) return false;
  gridViewRef.value?.scrollToRowIndex(rowIndex);
  // Near the end the section may not reach the top; keep the clicked person highlighted.
  peopleSyncPausedUntil = performance.now() + 500;
  if (Number(libConfig.person.id) !== Number(personId)) {
    libConfig.person.id = Number(personId);
    libConfig.person.name = String(section.label || '');
  }
  return true;
}

// Scrolling the People view moves the highlighted person in the sidebar.
function syncPersonFromScroll(scrollTop: number) {
  if (config.main.sidebarIndex === SIDEBAR.PERSON && libConfig.person.id === -1) return;
  if ((!isPeopleAllView.value && !isContinuousLibraryQuery()) || !isPeopleAllLoaded() || !gridViewRef.value?.getRowTop) return;
  if (performance.now() < peopleSyncPausedUntil) return;
  const groups = groupedTimelineGroups.value;
  let lo = 0;
  let hi = groups.length - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const top = gridViewRef.value.getRowTop(Number(groups[mid].rowIndex || 0));
    if (top >= 0 && top <= scrollTop + 8) {
      found = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  applyPersonSection(groups[Math.max(0, found)]);
}

// The person section now at the top of the grid becomes the sidebar's person.
function applyPersonSection(section: any) {
  const personId = Number(section?.groupId || 0);
  if (!personId) return;
  if (isContinuousLibraryQuery() && config.main.sidebarIndex !== SIDEBAR.PERSON) {
    peopleScrollSyncId = personId;
    config.main.sidebarIndex = SIDEBAR.PERSON;
  }
  if (personId === Number(libConfig.person.id)) return;
  peopleScrollSyncId = personId;
  libConfig.person.id = personId;
  libConfig.person.name = String(section.label || '');
}

// ---- Picasa Folders view: one flat list of every folder with pictures, one section
// each (the sidebar shows the same list). A sidebar click scrolls to the folder's
// section and scrolling moves the sidebar highlight; neither reloads.
const isFoldersAllView = computed(() =>
  config.main.sidebarIndex === SIDEBAR.ALBUM
  && libConfig.activePane !== 'collection'
  && tempViewMode.value === 'none'
);
const isFoldersAllLoaded = () => groupedModeActive.value && isFoldersAllQuery();
const folderSectionIn = (path: string | null | undefined) =>
  path ? groupedTimelineGroups.value.find((group: any) => String(group.groupId) === path) : undefined;
// Folder path set by scrolling (the sidebar follows the grid), so it is not scrolled to.
let folderScrollSyncPath = '';
let folderSyncPausedUntil = 0;

// The section the album selection points at: '' = the top of the list, null = the
// folder has no section (no pictures of its own), so it keeps the single-folder view.
function folderViewTargetFor(
  hasSection: (path: string) => boolean,
  firstSectionUnder: (root: string) => string | undefined,
): string | null {
  const album = libConfig.album;
  if (!album.id) return '';
  const path = String(album.folderPath || '');
  if (album.selected) return path ? (firstSectionUnder(path) || '') : '';
  return path && hasSection(path) ? path : null;
}

async function resolveFolderViewTarget() {
  const sections = await loadFolderSections();
  return folderViewTargetFor(
    path => !!folderSectionOf(path),
    root => sections.find(section => isWithinRootPath(section.path, root))?.path,
  );
}

function loadedFolderViewTarget() {
  return folderViewTargetFor(
    path => !!folderSectionIn(path),
    root => {
      const group = groupedTimelineGroups.value.find((g: any) => isWithinRootPath(String(g.groupId), root));
      return group ? String(group.groupId) : undefined;
    },
  );
}

// A selection change that only moves within the loaded Folders view.
const isFolderViewMove = () =>
  isFoldersAllView.value && isFoldersAllLoaded() && loadedFolderViewTarget() !== null;

function showFoldersAllView(target: string, requestId: number) {
  contentTitle.value = localeMsg.value.sidebar?.album || 'Folders';
  // The list opens with the People sections: their session (Confirm all keeps tiles in place,
  // x'd tiles stay dimmed with Undo) starts with it, not at the first reload after a tick.
  if (!peopleAllSession) startPeopleSession();
  peopleAllSession = true;
  const keepingPlace = pendingRestoreScrollTop.value !== null;
  // The sidebar follows the grid only once the list is in place.
  folderSyncPausedUntil = Number.POSITIVE_INFINITY;
  peopleSyncPausedUntil = Number.POSITIVE_INFINITY;
  getFileList({ peopleAll: true, foldersAll: true, personSince: personFaces.sessionSince, folderSort: FOLDER_VIEW_SORT }, requestId).then(async () => {
    if (requestId !== currentContentRequestId) return;
    // New or removed folders since the sidebar list was loaded: refresh it.
    if (groupedTimelineGroups.value.filter((g: any) => !Number(g.groupId)).length !== folderSections.list.length) void loadFolderSections(true);
    await waitForGroupedGridLayout();
    if (requestId !== currentContentRequestId) return;
    if (keepingPlace) {
      folderSyncPausedUntil = performance.now() + 500;
    } else if (!(await scrollToFolderSection(startupFolderPosition?.folderPath || target || String(groupedTimelineGroups.value.find((g: any) => !Number(g.groupId))?.groupId || ''), startupFolderPosition))) {
      folderSyncPausedUntil = 0;
      syncFolderFromScroll(gridViewRef.value?.getScrollTop?.() ?? 0);
    }
    peopleSyncPausedUntil = performance.now() + 500;
  }).catch(() => {
    if (requestId !== currentContentRequestId) return;
    folderSyncPausedUntil = 0;
    peopleSyncPausedUntil = 0;
  }).finally(() => {
    if (requestId === currentContentRequestId) {
      uiStore.startupContentReady = true;
      startupFolderPosition = null;
      const range = startupVisibleRange;
      startupVisibleRange = null;
      if (range) {
        const folder = folderSectionIn(libConfig.album.folderPath);
        if (folder && range.endIndex >= folder.rowIndex && range.startIndex <= folder.rowIndex + folder.count) {
          handleVisibleRangeUpdate(range);
        }
      }
    }
  });
}

async function scrollToFolderSection(path: string, position: any = null) {
  const section = folderSectionIn(path);
  if (!section) return false;
  scheduleNeighbourPrefetch(path);
  folderViewportPosition.value = position;
  if (nativeGridOn.value) {
    // The native grid reports its section only while wheel-scrolling: ignore reports until the
    // jump has settled (the page grid underneath must still record where it landed).
    folderSyncPausedUntil = performance.now() + 500;
    nativeTopSection.value = section;
    await nativeGridReady;
    await nativeGridScrollTo(Number(section.rowIndex || 0), position);
  }
  await nextTick();
  if (position) {
    const row = Number(section.rowIndex || 0) + (position.itemIndex === null ? 0 : 1 + position.itemIndex);
    gridViewRef.value?.restoreViewportPosition?.(row, position.within);
  } else gridViewRef.value?.scrollToRowIndex(Number(section.rowIndex || 0));
  // Near the end the section may not reach the top; keep the clicked folder highlighted.
  folderSyncPausedUntil = performance.now() + 500;
  return true;
}

// Scrolling the Folders view moves the highlighted folder in the sidebar.
function syncFolderFromScroll(scrollTop: number) {
  if (config.main.sidebarIndex === SIDEBAR.PERSON && libConfig.person.id === -1) return;
  if ((!isFoldersAllView.value && !isContinuousLibraryQuery()) || !isFoldersAllLoaded() || !gridViewRef.value?.getRowTop) return;
  if (performance.now() < folderSyncPausedUntil) return;
  const groups = groupedTimelineGroups.value;
  let lo = 0;
  let hi = groups.length - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const top = gridViewRef.value.getRowTop(Number(groups[mid].rowIndex || 0));
    if (top >= 0 && top <= scrollTop + 8) {
      found = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  applyFolderSection(groups[Math.max(0, found)]);
}

// The folder section now at the top of the grid becomes the sidebar's folder.
function applyFolderSection(group: any) {
  const path = String(group?.groupId || '');
  if (Number(path) > 0) return;
  scheduleNeighbourPrefetch(path);
  const album = libConfig.album;
  if (isContinuousLibraryQuery() && config.main.sidebarIndex !== SIDEBAR.ALBUM) {
    folderScrollSyncPath = path;
    config.main.sidebarIndex = SIDEBAR.ALBUM;
  }
  if (!path || (!album.selected && album.folderPath === path)) return;
  const section = folderSectionOf(path);
  if (!section) return;
  folderScrollSyncPath = path;
  album.id = section.albumId;
  album.folderId = section.folderId;
  album.folderPath = path;
  album.selected = false;
}

// The suggestion count jumps within the person's section; "?" keeps its separate review.
async function handlePersonSuggestions(event: Event) {
  const personId = Number((event as CustomEvent).detail?.personId || 0);
  if (!isPeopleAllLoaded() || !peopleSectionOf(personId)) return;
  const requestId = currentContentRequestId;
  await whenPersonFacesLoaded(personId);
  if (requestId !== currentContentRequestId) return;
  const ids = await getCachedGroupFileIds(String(personId));
  if (requestId !== currentContentRequestId) return;
  const suggestions = personFaces.people.get(personId)?.suggestions;
  const offset = ids.findIndex((id: number) => suggestions?.has(id));
  if (offset >= 0) await scrollToPersonSection(personId, offset);
}

// A section header's "?" button: that person's suggestions only (single-person view).
async function handlePersonReview(event: Event) {
  const { personId, name } = (event as CustomEvent).detail || {};
  if (!personId) return;
  if (Number(libConfig.person.id) !== Number(personId)) {
    peopleScrollSyncId = Number(personId);
    libConfig.person.id = Number(personId);
    libConfig.person.name = name || null;
    await nextTick();
  }
  personFaces.ignoredMode = false;
  personFaces.reviewMode = true;
}
// Reviewed faces restack using loaded thumbnails; removals retain a brief Undo period.
// Learned suggestions are appended while keeping the visible person's position.
async function handleFaceSuggestionsChanged(event: Event) {
  const detail = (event as CustomEvent).detail || {};
  const inPeopleView = isPeopleAllView.value && isPeopleAllLoaded();
  if (!isPersonView.value) return;
  if (tempViewMode.value === 'person') {
    if (detail.personId === libConfig.person.id && detail.reload) {
      void enterPersonTempView(Number(libConfig.person.id), libConfig.person.name || '');
    }
    return;
  }
  if (tempViewMode.value !== 'none') return;
  if (!inPeopleView && detail.personId !== libConfig.person.id) return;
  if (detail.restack) {
    pendingRestackPersonIds.add(String(detail.personId));
    if (personRestackTimer) clearTimeout(personRestackTimer);
    personRestackTimer = setTimeout(() => {
      personRestackTimer = undefined;
      void restackReviewedFaces();
    }, 700);
    return;
  }
  const reloadKeepingPlace = () => {
    pendingRestoreScrollTop.value = gridViewRef.value?.getScrollTop() ?? null;
    pendingKeepPeopleRows = inPeopleView && !detail.reload;
    if (inPeopleView) {
      const section = peopleSectionOf(libConfig.person.id);
      const top = section && gridViewRef.value?.getRowTop(Number(section.rowIndex));
      if (typeof top === 'number' && top >= 0) {
        pendingRestorePersonAnchor = {
          personId: Number(libConfig.person.id),
          offset: (pendingRestoreScrollTop.value ?? 0) - top,
        };
      }
    }
    void updateContent(true);
  };
  if (detail.reload) {
    reloadKeepingPlace();
    return;
  }
  if (inPeopleView) {
    // Learned suggestions go to the end of that person's section: the rows below move.
    if ((detail.appended || []).length > 0) reloadKeepingPlace();
    return;
  }
  const appended: number[] = (detail.appended || []).filter(
    (id: number) => !fileList.value.some((f: any) => f?.id === id)
  );
  if (appended.length === 0) return;
  if (groupedModeActive.value || personFaces.ignoredMode) {
    reloadKeepingPlace();
    return;
  }
  const files = await getFilesByIds(appended);
  if (!Array.isArray(files) || files.length === 0) return;
  if (!isPersonView.value || detail.personId !== libConfig.person.id) return;
  const fresh = files.filter((f: any) => !fileList.value.some((x: any) => x?.id === f.id));
  fileList.value.push(...fresh);
  totalFileCount.value = fileList.value.length;
  totalFileSize.value += fresh.reduce((t: number, f: any) => t + Number(f?.size || 0), 0);
}

async function restackReviewedFaces() {
  if (!isPersonView.value || tempViewMode.value !== 'none') return;
  const scrollTop = gridViewRef.value?.getScrollTop() ?? 0;
  if (isPeopleAllView.value && isPeopleAllLoaded()) {
    pendingRestoreScrollTop.value = scrollTop;
    pendingKeepPeopleRows = true;
    await updateContent(true);
    return;
  }
  pendingRestackPersonIds.clear();
  if (groupedModeActive.value) {
    pendingRestoreScrollTop.value = scrollTop;
    await updateContent(true);
    return;
  }
  const requestId = currentContentRequestId;
  const [ids, summary] = await Promise.all([getCurrentQueryFileIds(), getCurrentQueryCountAndSum()]);
  if (requestId !== currentContentRequestId || !Array.isArray(ids)) return;
  const files = new Map(fileList.value.filter(isRealFileItem).map(file => [Number(file.id), file]));
  const retained = new Set(ids.map(Number));
  for (const id of [...selectedFileIds]) if (!retained.has(id)) unselectFileFromSelection(id);
  currentContentRequestId++;
  fileList.value = ids.map((id, index) => files.get(Number(id)) || {
    id: `ph-${index}`, isPlaceholder: true, name: '', size: 0,
  });
  totalFileCount.value = ids.length;
  if (summary) totalFileSize.value = Number(summary[1] || 0);
  selectedItemIndex.value = Math.min(selectedItemIndex.value, ids.length - 1);
  await nextTick();
  gridViewRef.value?.refreshLayout?.();
  gridViewRef.value?.scrollToPosition(scrollTop);
  const start = Math.max(0, lastVisibleRange.start);
  const end = Math.min(ids.length, Math.max(start + selectionChunkSize.value, lastVisibleRange.end));
  await fetchDataRange(start, end);
}
import { ask } from '@tauri-apps/plugin-dialog';

async function promptIgnoreAll() {
  const n = personSuggestionCount.value;
  const name = libConfig.person.name || 'this person';
  const ok = await ask(
    `Ignore all ${n.toLocaleString()} suggested ${n === 1 ? 'face' : 'faces'} for ${name}? You can restore them later from the person's Ignored list.`,
    { title: 'Ignore all suggestions', kind: 'warning', okLabel: 'Ignore all', cancelLabel: 'Cancel' },
  );
  if (ok) void resolveSuggestions(false);
}

function toggleIgnoredMode() {
  personFaces.reviewMode = false;
  personFaces.ignoredMode = !personFaces.ignoredMode;
}
watch(() => [personFaces.ignoredMode, personFaces.reviewMode], () => {
  if (!isPersonView.value) return;
  selectedItemIndex.value = 0;
  scrollPosition.value = 0;
  if (tempViewMode.value === 'person') void enterPersonTempView(Number(libConfig.person.id), libConfig.person.name || '');
  else if (tempViewMode.value === 'none') void updateContent(true, false);
});
onMounted(() => {
  window.addEventListener('lapcasa-person-suggestions', handlePersonSuggestions);
  window.addEventListener('lapcasa-face-suggestions-changed', handleFaceSuggestionsChanged);
  window.addEventListener('lapcasa-person-review', handlePersonReview);
});
onBeforeUnmount(() => {
  window.removeEventListener('lapcasa-person-suggestions', handlePersonSuggestions);
  window.removeEventListener('lapcasa-face-suggestions-changed', handleFaceSuggestionsChanged);
  window.removeEventListener('lapcasa-person-review', handlePersonReview);
  stopNativeGridSection?.();
  stopNativeGridZoom?.();
  stopNativeGridScroll?.();
  stopNativeGridControl?.();
});
// The native grid reports the section at its top while scrolling; the sidebar follows it.
let stopNativeGridSection: (() => void) | null = null;
void listen<{ rowIndex: number }>('native-grid-section', ({ payload }) => {
  if (!nativeGridOn.value) return;
  const group = groupedTimelineGroups.value.find((g: any) => Number(g.rowIndex) === payload.rowIndex);
  if (!group) return;
  // A queued report from before a sidebar jump must not replace its pinned header.
  if (isPeopleAllQuery() && performance.now() < peopleSyncPausedUntil) return;
  nativeTopSection.value = group;
  // Calendar's date sections (Build 43): the group id is the section's start time, not a person;
  // the Timeline lens follows it.
  if (isCalendarDateSections.value) {
    setHistogramLensFromTime(Number(group.groupId || 0));
    return;
  }
  // LAP-091: the Timeline lens follows the folder at the top (its first photo's month)
  if (!(Number(group.groupId) > 0)) setHistogramLensFromTime(Number(folderSectionOf(String(group.groupId || ''))?.dateMin || 0));
  // Only the People / Folders list's sections are people and folders: a late report from
  // Calendar's date sections (numeric ids) once Folders is shown opened People (Build 44).
  if (!isPeopleAllQuery() && !isFoldersAllQuery()) return;
  if (Number(group.groupId) > 0) {
    if (isPeopleAllQuery() && performance.now() >= peopleSyncPausedUntil) applyPersonSection(group);
  } else if (performance.now() >= folderSyncPausedUntil) {
    applyFolderSection(group);
  }
}).then((off) => { stopNativeGridSection = off; });
// The native grid's place (Build 46): its wheel and jumps move the page's scrollbar thumb; the page
// grid under it does not scroll with the wheel.
let stopNativeGridScroll: (() => void) | null = null;
void listen<{ ratio: number; position?: any }>('native-grid-scroll', ({ payload }) => {
  if (!nativeGridOn.value) return;
  const maxIndex = Math.max(1, scrollbarTotal.value - scrollbarPageSize.value);
  scrollPosition.value = Math.round(Math.min(1, Math.max(0, Number(payload.ratio) || 0)) * maxIndex);
  if (uiStore.startupContentReady && payload.position) {
    folderViewportPosition.value = null;
    rememberFolderPosition(payload.position);
  }
}).then((off) => { stopNativeGridScroll = off; });
// Ctrl+wheel over the native grid (LAP-072): the page never sees that wheel, so the grid sends it.
// The new tile size reaches the grid through the gridSize watcher, which keeps the pointer's row.
let stopNativeGridZoom: (() => void) | null = null;
void listen<{ zoomIn: boolean }>('native-grid-zoom', ({ payload }) => {
  if (!nativeGridOn.value || getActivePreviewMode() !== 'none' || uiStore.mapActive) return;
  stepGridZoom(payload.zoomIn);
}).then((off) => { stopNativeGridZoom = off; });

// Review controls drawn by the native grid (tick / x / Undo under a face, the orange
// header's buttons) do exactly what the page's own controls do.
let stopNativeGridControl: (() => void) | null = null;
void listen<{ kind: string; personId: number; fileId?: number; name?: string; action: string }>('native-grid-control', async ({ payload }) => {
  if (!nativeGridOn.value) return;
  const personId = Number(payload.personId);
  if (payload.kind === 'face') {
    const fileId = Number(payload.fileId);
    if (payload.action === 'undo') {
      if (!personFaces.people.has(personId)) await whenPersonFacesLoaded(personId);
      await undoIgnore([fileId], personId);
    } else {
      await handlePersonFaceAction(payload.action, fileId, personId);
    }
    return;
  }
  if (!personFaces.people.has(personId)) await whenPersonFacesLoaded(personId);
  if (payload.action === 'confirm-all') {
    await resolveSuggestions(true, null, personId);
  } else if (payload.action === 'ignore-all') {
    const n = personFaces.people.get(personId)?.suggestions.size ?? 0;
    const ok = await ask(
      `Ignore all ${n.toLocaleString()} suggested ${n === 1 ? 'face' : 'faces'} for ${payload.name}? You can restore them later from the person's Ignored list.`,
      { title: 'Ignore all suggestions', kind: 'warning', okLabel: 'Ignore all', cancelLabel: 'Cancel' },
    );
    if (ok) await resolveSuggestions(false, null, personId);
  } else if (payload.action === 'suggestions') {
    window.dispatchEvent(new CustomEvent('lapcasa-person-suggestions', { detail: { personId } }));
  } else if (payload.action === 'review') {
    window.dispatchEvent(new CustomEvent('lapcasa-person-review', { detail: { personId, name: payload.name } }));
  }
}).then((off) => { stopNativeGridControl = off; });

// Right-click on a native tile: select it as the page does, then open the tile's menu.
const nativeTileMenuRef = ref<any>(null);
const nativeMenuFile = ref<any>(null);
let nativeMenu = { index: -1, fileId: 0, personId: 0 };
const nativeFileMenuItems = useFileMenuItems(nativeMenuFile, localeMsg, isMac, t,
  (action: string) => handleItemAction({ action, index: nativeMenu.index }));
const nativeTileMenuItems = computed(() => {
  const base = nativeFileMenuItems.value as any[];
  const state = personFaces.people.get(nativeMenu.personId);
  const faceOnPerson = !!state && (state.confirmedFaces.has(nativeMenu.fileId) || state.suggestions.has(nativeMenu.fileId));
  if (!faceOnPerson) return base;
  return [
    { label: 'Not this person', action: () => void handlePersonFaceAction('exclude-person', nativeMenu.fileId, nativeMenu.personId) },
    { label: '-', action: null },
    ...base,
  ];
});
async function handleNativeGridContext(payload: { fileIndex: number; fileId: number; personId: number | null; select: boolean; clientX: number; clientY: number }) {
  const index = Number(payload.fileIndex);
  const personId = Number(payload.personId || 0);
  if (!(await loadGroupedFileAtIndex(index, Number(payload.fileId), personId))) return;
  if (personId > 0 && !personFaces.people.has(personId)) await whenPersonFacesLoaded(personId);
  nativeMenu = { index, fileId: Number(payload.fileId), personId };
  nativeMenuFile.value = fileList.value[index];
  // The menu first, then the selection: selecting in the whole People list costs a few
  // hundred ms of page work, which would otherwise hold the menu off the screen.
  await nativeTileMenuRef.value?.open?.(payload.clientX, payload.clientY);
  if (payload.select) requestAnimationFrame(() => setTimeout(() => handleItemClicked(index), 0));
}
let suppressPersonContextRefresh = false;
const dedupQueryParams = computed(() => {
  return { ...currentQueryParams.value };
});
const dedupCollectionId = computed(() =>
  currentQuerySource.value === 'collection' ? currentCollectionId.value : null
);
const dedupFileIds = computed(() =>
  currentQuerySource.value === 'search'
    ? [...currentSearchFileIds.value]
    : currentQuerySource.value === 'smart'
      ? dedupSmartFileIds.value
      : null
);

const dedupScanKey = computed(() => {
  if (dedupSourceVersion.value <= 0) return '';
  if (currentQuerySource.value === 'smart' && dedupFileIds.value === null) return '';
  return `query:${JSON.stringify(dedupQueryParams.value)}|collection:${dedupCollectionId.value ?? ''}|files:${JSON.stringify(dedupFileIds.value)}`;
});
const similarPhotoGroupingThreshold = computed(() => {
  const index = config.settings.similarPhotos?.groupingThresholdIndex ?? 1;
  return config.similarPhotoGroupingThresholds[index] ?? 0.93;
});
const similarViewVersion = ref(0);
const similarScanKey = ref('');
watch([dedupScanKey, similarPhotoGroupingThreshold], ([key, threshold]) => {
  similarScanKey.value = key
    ? `${key}|threshold:${threshold}|similar-view:${++similarViewVersion.value}`
    : '';
}, { immediate: true });

const currentTitleIcon = computed(() => {
  if (libConfig.activePane === 'collection') return IconBookmark;
  switch (tempViewMode.value) {
    case 'none':
      if (contentTitle.value) {
        switch (config.main.sidebarIndex) {
          case SIDEBAR.LIBRARY:
            switch (libConfig.library.item) {
              case LIB_ITEM.ALL: return IconFiles;
              case LIB_ITEM.FAV: return IconHeartFilled;
              case LIB_ITEM.RATINGS: return libConfig.rating.item > 0 || libConfig.rating.item === RATE.ALL ? IconStarFilled : IconStar;
              case LIB_ITEM.CULLING:
                return libConfig.culling.item === CULLING.PICK
                  ? IconFlagFilled
                  : libConfig.culling.item === CULLING.REJECT
                    ? IconFlagOff
                    : IconFlag;
              case LIB_ITEM.SUBJECTS: return IconBolt;
              case LIB_ITEM.TODAY: return IconHistory;
              default: return IconFiles;
            }
          case SIDEBAR.ALBUM:
              return libConfig.album.selected || config.settings.showSubfolderFiles ? IconFolders : IconFolder;
          case SIDEBAR.SMART_ALBUM: return IconFolderCog;
          case SIDEBAR.SEARCH: return IconSearch;
          case SIDEBAR.CALENDAR:
            return config.calendar.view === 'months'
              ? IconCalendarMonth
              : config.calendar.view === 'days'
                ? IconCalendarDay
                : IconCalendar;
          case SIDEBAR.TAG: return IconTag;
          case SIDEBAR.PERSON: return IconPerson;
          case SIDEBAR.LOCATION: return IconLocation;
          case SIDEBAR.CAMERA: return config.camera.isCamera ? IconCamera : IconCameraAperture;
          default: return IconFiles;
        }
      }
      return null;
    case 'similar': return IconPhotoSearch;
    case 'album': return IconFolderSearch;
    case 'person': return IconPersonSearch;
    case 'camera': return IconCamera;
    case 'lens': return IconCameraAperture;
    case 'location': return IconLocation;
    default: return null;
  }
});

const backupState = ref<any>(null);

let unlistenKeydown: () => void;
let unlistenExternalSearch: (() => void) | undefined;
let lastExternalSearchId = -1;

function applyExternalSearch(payload: any) {
  if (!payload || !Array.isArray(payload.tokens) || payload.id <= lastExternalSearchId) return;
  if (!payload.tokens.every((token: any) => token.type === 'ids' && typeof token.value === 'string')) return;
  lastExternalSearchId = payload.id;
  libConfig.search.searchTokens = payload.tokens;
  libConfig.search.searchText = payload.text || '';
  libConfig.search.searchHistoryIndex = -1;
  libConfig.activePane = 'main';
  config.main.sidebarIndex = SIDEBAR.SEARCH;
  uiStore.requestCountUpdate({ source: 'search', text: payload.text || '' });
}
let unlistenImageViewer: () => void;
let unlistenImageEditor: (() => void) | null = null;
let unlistenFaceIndexProgress: (() => void) | null = null;
let unlistenLibraryTotalRefreshed: (() => void) | null = null;
let unlistenImportFilesAdded: (() => void) | null = null;
let unlistenPasteClipboard: (() => void) | null = null;
let unlistenFolderMtimeSynced: (() => void) | null = null;

let resizeObserver: ResizeObserver | null = null;
let contentUpdateTimer: ReturnType<typeof setTimeout> | null = null;
let contentQueryRefreshPending = false;
let sidebarCountRequestId = 0;

function scheduleContentRefresh(task: () => void) {
  if (contentUpdateTimer) {
    clearTimeout(contentUpdateTimer);
  }
  contentUpdateTimer = setTimeout(() => {
    contentUpdateTimer = null;
    task();
  }, 0);
}

function waitForContentLoadingPaint() {
  if (!uiStore.startupContentReady) return nextTick();
  return new Promise<void>(resolve => {
    requestAnimationFrame(() => setTimeout(resolve, 0));
  });
}

function refreshContentFromSelectionChange() {
  // In single-select mode, retain the active file before the config watcher
  // resets the viewport. This covers grouping changes as well as sorting and
  // filters that are not initiated by a toolbar handler.
  if (!selectMode.value && selectedItemIndex.value >= 0) {
    rememberFocusedFileForPresentationRefresh();
  }

  if (!selectMode.value || selectedCount.value === 0) {
    scrollPosition.value = 0;
    gridViewRef.value?.scrollToPosition(0);
    // Keep the file index intact until its new position is resolved. A view
    // change clears pendingFocusedFileId and therefore retains the old reset.
    if (!pendingFocusedFileId) selectedItemIndex.value = 0;
  }
  updateContent();
  // Reset ImageViewer context if open (without focusing/showing it)
  openImageViewer(selectedItemIndex.value, false, true);
}

onMounted(() => {
  if (gridScrollContainerRef.value) {
    resizeObserver = new ResizeObserver((entries) => {
      for (const entry of entries) {
        containerHeight.value = entry.contentRect.height;
        containerWidth.value = entry.contentRect.width;
      }
    });
    resizeObserver.observe(gridScrollContainerRef.value);
    
    // Initial values
    containerHeight.value = gridScrollContainerRef.value.clientHeight;
    containerWidth.value = gridScrollContainerRef.value.clientWidth;
  }

  migrateRightPanelWidthToPixels();
  window.addEventListener('resize', handleWindowResize);
});

onBeforeUnmount(() => {
  stopSlideShow();
  clearRightPanelAnimationTimer();
  if (contentUpdateTimer) {
    clearTimeout(contentUpdateTimer);
    contentUpdateTimer = null;
  }
  window.removeEventListener('resize', handleWindowResize);
  if (resizeObserver) {
    resizeObserver.disconnect();
  }
  if (unlistenKeydown) unlistenKeydown();
  if (unlistenImageViewer) unlistenImageViewer();
  if (unlistenImageEditor) unlistenImageEditor();
  if (unlistenLibraryTotalRefreshed) unlistenLibraryTotalRefreshed();
  if (unlistenImportFilesAdded) unlistenImportFilesAdded();
  if (unlistenPasteClipboard) unlistenPasteClipboard();
  if (unlistenFolderMtimeSynced) unlistenFolderMtimeSynced();
});

async function refreshImportedAlbumContent(albumId: number) {
  if (
    config.main.sidebarIndex !== SIDEBAR.ALBUM
    || Number(libConfig.album.id || 0) !== albumId
  ) return;

  const requestId = ++currentContentRequestId;
  if (libConfig.album.selected) {
    await getFileList({ searchAllSubfolders: libConfig.album.folderPath }, requestId);
    return;
  }

  const folderPath = libConfig.album.folderPath || '';
  if (!folderPath) return;
  await getFileList(
    config.settings.showSubfolderFiles
      ? { searchAllSubfolders: folderPath }
      : { searchFolder: folderPath },
    requestId,
  );
}

// New event handlers for GridView
function handleItemClicked(
  index: number,
  modifiers: { shiftKey?: boolean; metaKey?: boolean; ctrlKey?: boolean } = {}
) {
  if (!ensureGroupedFileAtIndex(index)) {
    if (!nativeGridOn.value) return;
    const row = loadGroupedFileAtIndex(index);
    if (selectMode.value || modifiers.shiftKey || modifiers.ctrlKey || modifiers.metaKey) {
      void row.then(ok => { if (ok) handleItemClicked(index, modifiers); });
      return;
    }
    // A plain click selects by index. Waiting for metadata here can replay the
    // click after the first arrow has already moved the selection.
  }
  keyboardSelectionKeepsPanelClosed.value = selectMode.value || !!(modifiers.shiftKey || modifiers.metaKey || modifiers.ctrlKey);
  const shiftKey = !!modifiers.shiftKey;
  const toggleSelection = !!(modifiers.metaKey || modifiers.ctrlKey);

  if (!selectMode.value && shiftKey && selectedItemIndex.value >= 0 && selectedItemIndex.value !== index) {
    checkUnsavedChanges(() => {
      void selectRangeFromSingleSelection(selectedItemIndex.value, index);
    });
    return;
  }

  if (!selectMode.value && toggleSelection && selectedItemIndex.value >= 0) {
    checkUnsavedChanges(() => {
      const anchorIndex = selectedItemIndex.value;
      handleSelectMode(true);
      keyboardSelectionKeepsPanelClosed.value = true;
      setItemSelected(anchorIndex, true);

      selectedItemIndex.value = index;
      if (index !== anchorIndex) {
        void handleItemSelectToggled(index);
      }
    });
    return;
  }

  if (index === selectedItemIndex.value) {
    if (selectMode.value) {
      void handleItemSelectToggled(index, shiftKey);
    }
    return;
  }
  
  checkUnsavedChanges(() => {
    selectedItemIndex.value = index;
    if (selectMode.value) {
      void handleItemSelectToggled(index, shiftKey);
    } else {
      lastSelectedIndex.value = index;
    }
  });
}

// Double click grid view item
function handleItemDblClicked(
  index: number,
  modifiers: { shiftKey?: boolean; metaKey?: boolean; ctrlKey?: boolean } = {}
) {
  if (!ensureGroupedFileAtIndex(index)) {
    if (nativeGridOn.value) void loadGroupedFileAtIndex(index).then(ok => { if (ok) handleItemDblClicked(index, modifiers); });
    return;
  }
  const openInNewWindow = !!(
    modifiers.shiftKey || modifiers.metaKey || modifiers.ctrlKey
  );
  if (openInNewWindow) {
    checkUnsavedChanges(() => {
      selectedItemIndex.value = index;
      openImageViewer(index, true);
    });
    return;
  }

  checkUnsavedChanges(() => {
    selectedItemIndex.value = index;
    if (fileList.value[index]?.file_type === 1) void openImageEditor(index);
    else if (!isFilmstripView.value) {
      showQuickView.value = true;
      quickViewZoomFit.value = true;
    }
  });
}

// Track last selected index for shift-click range selection
const lastSelectedIndex = ref(-1);
const keyboardSelectionAnchorIndex = ref(-1);
let keyboardSelectionGeneration = 0;

async function hydrateSelectionRange(startIndex: number, endIndex: number) {
  const start = Math.max(0, Math.min(startIndex, endIndex));
  const end = Math.min(fileList.value.length - 1, Math.max(startIndex, endIndex));
  if (start > end) return false;

  if (groupedModeActive.value) {
    const rowStart = getGroupedRowIndexForFileIndex(start);
    const rowEnd = getGroupedRowIndexForFileIndex(end);
    if (rowStart < 0 || rowEnd < 0) return false;
    await fetchGroupedRowsRange(Math.min(rowStart, rowEnd), Math.max(rowStart, rowEnd) + 1);
    for (let i = start; i <= end; i++) {
      if (!isRealFileItem(fileList.value[i]) && !ensureGroupedFileAtIndex(i)) {
        return false;
      }
    }
    return true;
  }

  const hasPlaceholders = fileList.value
    .slice(start, end + 1)
    .some(isPendingFileItem);
  return !hasPlaceholders || await hydrateRangeForSelection(start, end + 1);
}

async function selectRangeFromSingleSelection(anchorIndex: number, targetIndex: number) {
  const start = Math.min(anchorIndex, targetIndex);
  const end = Math.max(anchorIndex, targetIndex);
  if (!await hydrateSelectionRange(start, end)) {
    toast.error(t('info_panel.selection_load_failed'));
    return;
  }

  clearLoadedSelectionFlags();
  resetSelectionSummary();
  groupSelectedCountMap.value = {};
  groupSelectedSizeMap.value = {};
  selectMode.value = true;
  showQuickView.value = false;
  stopSlideShow();
  if (config.rightPanel.mode === 'dedup') {
    config.rightPanel.show = false;
  }

  for (let i = start; i <= end; i++) {
    if (isRealFileItem(fileList.value[i])) {
      setItemSelected(i, true);
    }
  }

  selectedItemIndex.value = targetIndex;
  lastSelectedIndex.value = targetIndex;
}

async function handleItemSelectToggled(index: number, shiftKey: boolean = false) {
  if (!ensureGroupedFileAtIndex(index)) return;
  const targetItem = fileList.value[index];
  if (!targetItem) return;

  if (shiftKey && lastSelectedIndex.value !== -1 && lastSelectedIndex.value !== index) {
    // Range selection: select all items between lastSelectedIndex and index
    const start = Math.min(lastSelectedIndex.value, index);
    const end = Math.max(lastSelectedIndex.value, index);
    
    // Set all items in range to the same selection state as the target item
    const targetState = !targetItem.isSelected;
    if (!await hydrateSelectionRange(start, end)) {
      toast.error(t('info_panel.selection_load_failed'));
      return;
    }
    for (let i = start; i <= end; i++) {
      if (isRealFileItem(fileList.value[i])) {
        setItemSelected(i, targetState);
      }
    }
  } else {
    // Single toggle
    setItemSelected(index, !targetItem.isSelected);
  }

  // Checkbox clicks do not bubble to handleItemClicked. Keep the operated
  // thumbnail as the current item even when this click unchecks it.
  selectedItemIndex.value = index;
  
  // Update last selected index
  lastSelectedIndex.value = index;
}

function toggleKeyboardSelection(direction: 'prev' | 'next') {
  if (getActivePreviewMode() !== 'none') return false;

  const currentIndex = selectedItemIndex.value;
  const nextIndex = direction === 'next' ? currentIndex + 1 : currentIndex - 1;
  if (currentIndex < 0 || nextIndex < 0 || nextIndex >= fileList.value.length) return false;
  if (!ensureGroupedFileAtIndex(nextIndex)) return false;
  const generation = keyboardSelectionGeneration;

  checkUnsavedChanges(() => {
    void (async () => {
      if (generation !== keyboardSelectionGeneration) return;
      if (keyboardSelectionAnchorIndex.value < 0) {
        keyboardSelectionAnchorIndex.value = currentIndex;
      }

      if (!selectMode.value) {
        handleSelectMode(true);
      }
      keyboardSelectionKeepsPanelClosed.value = true;

      const start = Math.min(keyboardSelectionAnchorIndex.value, nextIndex);
      const end = Math.max(keyboardSelectionAnchorIndex.value, nextIndex);
      const ready = await hydrateSelectionRange(start, end);
      if (generation !== keyboardSelectionGeneration) return;
      if (!ready) {
        toast.error(t('info_panel.selection_load_failed'));
        return;
      }
      for (let i = start; i <= end; i++) {
        if (isRealFileItem(fileList.value[i])) {
          setItemSelected(i, true);
        }
      }

      selectedItemIndex.value = nextIndex;
      lastSelectedIndex.value = nextIndex;
    })();
  });
  return true;
}

async function handleDateGroupSelect({ startIndex, endIndex, selected }: { startIndex: number; endIndex: number; selected: boolean }) {
  if (!selectMode.value) return;
  const start = Math.max(0, Math.min(Number(startIndex || 0), fileList.value.length));
  const end = Math.max(start, Math.min(Number(endIndex || start), fileList.value.length));
  if (start >= end) return;

  const needsLoad = fileList.value.slice(start, end).some(isPendingFileItem);
  if (needsLoad) {
    await fetchDataRange(start, end);
  }

  for (let i = start; i < end; i++) {
    if (isRealFileItem(fileList.value[i])) {
      setItemSelected(i, selected);
    }
  }

  lastSelectedIndex.value = selected ? start : -1;
}

async function handleGroupSelectToggled(groupRow: any, selected: boolean) {
  const groupId = String(groupRow?.group_id || '');
  if (!groupId || groupSelectionLoading.value[groupId]) return;

  groupSelectionLoading.value = {
    ...groupSelectionLoading.value,
    [groupId]: true,
  };

  try {
    const ids = await getCachedGroupFileIds(groupId);
    if (!ids || ids.length === 0) return;

    if (config.rightPanel.mode === 'dedup') {
      config.rightPanel.show = false;
    }
    selectMode.value = true;
    const idSet = new Set(ids.map(id => Number(id)).filter(id => Number.isFinite(id) && id > 0));
    const loadedById = new Map<number, number>();
    fileList.value.forEach((file, index) => {
      const fileId = Number(file?.id || 0);
      if (fileId) loadedById.set(fileId, index);
    });

    for (const fileId of idSet) {
      if (selected) selectedFileIds.add(fileId);
      else selectedFileIds.delete(fileId);

      const index = loadedById.get(fileId);
      if (index === undefined) continue;
      const file = fileList.value[index];
      if (isRealFileItem(file)) {
        file.isSelected = selected;
      }
    }

    const currentGroupCount = Number(groupSelectedCountMap.value[groupId] || 0);
    const currentGroupSize = Number(groupSelectedSizeMap.value[groupId] || 0);
    const nextGroupCount = selected ? Number(groupRow.count || idSet.size) : 0;
    const nextGroupSize = selected ? Number(groupRow.size || groupMetaMap.get(groupId)?.size || 0) : 0;
    updateGroupSelectedCount(groupId, nextGroupCount);
    updateGroupSelectedSize(groupId, nextGroupSize);
    selectedCount.value = Math.max(0, selectedCount.value + (nextGroupCount - currentGroupCount));
    selectedSize.value = Math.max(0, selectedSize.value + (nextGroupSize - currentGroupSize));

    if (selected) {
      let firstFileIndex = 0;
      for (const group of groupedTimelineGroups.value) {
        if (String(group.groupId) === groupId) {
          selectedItemIndex.value = firstFileIndex;
          lastSelectedIndex.value = firstFileIndex;
          break;
        }
        firstFileIndex += Number(group.count || 0);
      }
    }

    syncSelectionVersions();
  } catch (error) {
    console.error('handleGroupSelectToggled error:', error);
    toast.error(t('info_panel.selection_load_failed'));
  } finally {
    groupSelectionLoading.value = {
      ...groupSelectionLoading.value,
      [groupId]: false,
    };
  }
}

async function getCachedGroupFileIds(groupId: string) {
  const cached = groupFileIdsCache.get(groupId);
  if (cached) return cached;

  const result = currentQuerySource.value === 'collection' && currentCollectionId.value
    ? await getCollectionGroupFileIds(currentCollectionId.value, getGroupingQueryParams(), groupId)
    : currentQuerySource.value === 'smart' && currentSmartQueryParams.value
      ? await getSmartGroupFileIds(getGroupingQueryParams(), groupId)
      : await getGroupFileIds(getGroupingQueryParams(), groupId);
  const ids = Array.isArray(result)
    ? result
    : Array.isArray(result?.file_ids)
      ? result.file_ids
      : Array.isArray(result?.fileIds)
        ? result.fileIds
        : [];
  const normalized = ids.map((id: any) => Number(id)).filter((id: number) => Number.isFinite(id) && id > 0);
  groupFileIdsCache.set(groupId, normalized);
  return normalized;
}

function unselectFileFromSelection(fileId: number) {
  const targetId = Number(fileId);
  const file = fileList.value.find(item => Number(item?.id || 0) === targetId);
  if (!file) return;
  const index = fileList.value.indexOf(file);
  setItemSelected(index, false);
}

async function handleTimelineSelectItem(index: number) {
  if (groupedModeActive.value) {
    if (index < 0 || index >= totalRowCount.value) return;
    const fileIndex = getGroupedFileIndexForRowIndex(index);
    if (fileIndex < 0 || fileIndex >= fileList.value.length) return;
    const rowIndex = getGroupedRowIndexForFileIndex(fileIndex);
    if (rowIndex >= 0) {
      await fetchGroupedRowsRange(rowIndex, rowIndex + 1);
    }
    if (!ensureGroupedFileAtIndex(fileIndex)) return;
    if (fileIndex === selectedItemIndex.value) return;

    checkUnsavedChanges(() => {
      selectedItemIndex.value = fileIndex;
      if (!selectMode.value) {
        lastSelectedIndex.value = fileIndex;
      }
    });
    return;
  }

  if (index < 0 || index >= fileList.value.length) return;
  if (index === selectedItemIndex.value) return;

  checkUnsavedChanges(() => {
    selectedItemIndex.value = index;
  });
}

function clickRename() {
  if (selectMode.value) return;
  // Skip while an inline input is active (e.g. FileInfo rename, where Enter confirms the edit).
  if (uiStore.inputStack.length > 0) return;
  renamingFileName.value = extractFileName(fileList.value[selectedItemIndex.value].name);
  showRenameMsgbox.value = true;
}

async function clickSetAlbumCover() {
  const file = fileList.value[selectedItemIndex.value];
  const albumId = libConfig.album.id || file?.album_id;
  
  if (file && albumId) {
    try {
      const result = await setAlbumCover(albumId, file.id);
      if (result === null) throw new Error('Failed to update album cover');
      await tauriEmit('album-cover-changed', { albumId: albumId, fileId: file.id });
      toast.success(localeMsg.value.tooltip.set_album_cover.success);
    } catch (error) {
      toast.error(localeMsg.value.tooltip.set_album_cover.failed);
    }
  }
}

async function clickSetDesktopWallpaper() {
  const file = fileList.value[selectedItemIndex.value];
  if (!file?.file_path) return;
  const companionPath = file.media_subtype === 'raw_jpeg_pair'
    ? String(file.live_photo_video_path || '')
    : null;
  try {
    await setDesktopWallpaper(file.file_path, companionPath || null);
    toast.success(localeMsg.value.tooltip.set_desktop_wallpaper.success);
  } catch (error) {
    console.error('Failed to set desktop wallpaper:', error);
    toast.error(localeMsg.value.tooltip.set_desktop_wallpaper.failed);
  }
}

async function handlePersonTileAction(action: string, index: number) {
  const file = fileList.value[index];
  if (!file) return;
  await handlePersonFaceAction(action, Number(file.id), Number(file.face_person_id ?? personFaces.personId));
}

// Tick / x / "Not this person" on one person's face in a photo (or on the selection).
async function handlePersonFaceAction(action: string, fileId: number, personId: number) {
  // The native grid can act on a section the page has not loaded yet.
  if (personId > 0 && !personFaces.people.has(personId)) await whenPersonFacesLoaded(personId);
  const state = personFaces.people.get(personId);
  if (!fileId || !personId || !state) return;
  // A control on an unselected tile acts on that tile, not an unrelated selection.
  const useSelection = selectMode.value && selectedFileIds.has(fileId);
  const candidates = useSelection ? Array.from(selectedFileIds) : [fileId];
  const fileIds = candidates.filter(id => state.suggestions.has(id)
    || (action === 'exclude-person' && state.confirmedFaces.has(id)));
  if (!fileIds.length) return;
  if (action === 'exclude-person') {
    if (useSelection && fileIds.length > 1) {
      const name = groupedTimelineGroups.value.find(group => Number(group.groupId) === personId)?.label
        || libConfig.person.name || 'this person';
      const ok = await ask(
        `Remove these ${fileIds.length.toLocaleString()} selected faces from ${name}?`,
        { title: 'Not this person', kind: 'warning', okLabel: 'Remove selected faces', cancelLabel: 'Cancel' },
      );
      if (!ok) return;
    }
    await excludePersonFiles(fileIds, personId);
  } else {
    await resolveSuggestions(true, fileIds, personId);
  }
}

function handleItemAction(payload: { action: string, index: number }) {
  if (isSlideShow.value) return;

  const { action, index } = payload;
  if (index >= 0) selectedItemIndex.value = index; // Panel actions have no thumbnail index.
  if (action === 'open-photo-folder') {
    openPhotoFolder(fileList.value[index]);
    return;
  }

  if (action === 'exclude-person' || action === 'confirm-person') {
    void handlePersonTileAction(action, index);
    return;
  }

  if (action.startsWith('rating-')) {
    const rating = Number.parseInt(action.slice('rating-'.length), 10);
    if (!Number.isNaN(rating)) {
      void setSelectedFileRating(rating);
    }
    return;
  }

  if (action === 'auto-enhance') {
    const file = fileList.value[selectedItemIndex.value];
    if (file) {
      if ((payload as any).edits !== undefined) {
        file.edits = (payload as any).edits;
      }
      void syncFileMetaToImageViewer(file.id, { edits: file.edits });
    }
    return;
  }

  if (action.startsWith('culling-')) {
    const cullingFlag = action === 'culling-pick'
      ? 1
      : action === 'culling-reject'
        ? 2
        : action === 'culling-unreviewed'
          ? 0
          : -1;
    if (cullingFlag >= 0) {
      if (selectMode.value) {
        void selectModeSetCullingFlags(cullingFlag);
      } else {
        void setSelectedFileCullingFlag(cullingFlag);
      }
    }
    return;
  }
  if (action.startsWith('open-external-app:')) {
    void openInExternalApp(action.slice('open-external-app:'.length));
    return;
  }
  if (action === 'manage-external-apps') {
    showExternalAppsDialog.value = true;
    return;
  }

  if (action.startsWith('batch-edit:')) {
    const op = action.slice('batch-edit:'.length);
    void onBatchEdit(op);
    return;
  }

  const actionMap = {
    'open': () => openImageViewer(selectedItemIndex.value, true),
    'print': () => void printImage(selectedItemIndex.value),
    'edit': () => void openImageEditor(selectedItemIndex.value),
    'copy-all-effects': () => void onCopyAllEffects(),
    'copy-all-effects-selection': () => void onCopyAllEffectsSelection(),
    'paste-all-effects': () => void onPasteAllEffects(),
    'paste-all-effects-selection': () => void onPasteAllEffectsSelection(),
    'batch-rotate-cw': () => void rotateSelected(90),
    'batch-rotate-ccw': () => void rotateSelected(-90),
    'open-external-app': () => {
      void openInExternalApp();
    },
    'send-email': () => void sendSelectedByEmail(),
    'adjust-date-time': () => void openAdjustDate(),
    'geotag': () => void openGeotag(),
    'clear-geotags': () => void clearGeotags(),
    'create-collage': () => void openCollage(),
    'export-to-folder': () => void openExportToFolder(),
    'make-poster': () => void openPoster(),
    'compare-selected-images': () => {
      const files = getActionableSelectedItems().filter(item => item.file_type === 1 || item.file_type === 3);
      if (files.length < 2) return;
      void openImageViewer(0, true, false, {
        files,
        forceSplitCount: files.length === 2 ? 2 : 4,
      });
    },
    'copy': () => void clickCopyImages(fileList.value[selectedItemIndex.value]),
    'rename': clickRename,
    'move-within-library': () => showMoveTo.value = true,
    'move-to-folder': () => void onMoveToFolder(),
    'copy-to-folder': () => void onCopyToFolder(),
    'trash': () => openTrashMsgbox(),
    'remove-from-collection': () => {
      if (currentQuerySource.value === 'collection' && currentCollectionId.value) {
        void removeFileFromCurrentCollection(selectedItemIndex.value);
      }
    },
    'reveal': () => revealPath(fileList.value[selectedItemIndex.value].file_path),
    'refresh-file-info': () => selectMode.value ? startSelectedFileRefresh() : void updateFile(fileList.value[selectedItemIndex.value], true),
    'favorite': toggleFavorite,
    'hide': () => void setFilesHiddenState(true),
    'unhide': () => void setFilesHiddenState(false),
    'rotate': clickRotate,
    'info': toggleInfoPanel,
    'tag': clickTag,
    'add-to-collection': clickAddToCollection,
    'comment': () => showCommentMsgbox.value = true,
    'search-similar': () => enterSimilarSearchMode(fileList.value[selectedItemIndex.value]),
    'find-person': () => {
      enterPersonSearchMode(fileList.value[selectedItemIndex.value]);
    },
    'set-album-cover': clickSetAlbumCover,
    'set-desktop-wallpaper': () => void clickSetDesktopWallpaper(),
  };

  if ((actionMap as any)[action]) {
    // Check for unsaved changes before performing action, especially if it might change the context
    // Most actions here operate on `index` which becomes the selected index. 
    // If index is different from current selectedItemIndex, we should check.
    
    if (index !== selectedItemIndex.value) {
        checkUnsavedChanges(() => {
             (actionMap as any)[action]();
        });
    } else {
         (actionMap as any)[action]();
    }
  }
}

function requestNavigate(direction: 'prev' | 'next') {
  checkUnsavedChanges(() => {
    const viewer = showQuickView.value ? quickViewMediaRef.value : (isFilmstripView.value ? filmStripMediaRef.value : null);
    
    if (direction === 'next') {
      if (viewer) {
        viewer.triggerNext();
      } else {
        performNavigate('next');
      }
    } else {
      if (viewer) {
        viewer.triggerPrev();
      } else {
        performNavigate('prev');
      }
    }
  });
}

function performNavigate(direction: 'prev' | 'next') {
  checkUnsavedChanges(() => {
    if (direction === 'next') {
      if (selectedItemIndex.value < fileList.value.length - 1) {
        selectedItemIndex.value += 1;
      }
    } else {
      if (selectedItemIndex.value > 0) {
        selectedItemIndex.value -= 1;
      }
    }
  });
}

function updateScrollPosition(currentScrollTop: number, currentScrollHeight: number) {
    if (!isFilmstripView.value) {
      // Calculate max scroll top
      const totalRows = Math.ceil(scrollbarTotal.value / columnCount.value);
      const topPadding = 48;
      const bottomPadding = bottomChrome.value;
      
      // Determine effective scroll height
      // If provided (from event), use it. Otherwise calculate based on layout.
      let scrollHeight = currentScrollHeight;
      if (!scrollHeight) {
         const contentHeight = layoutContentHeight.value > 0
            ? layoutContentHeight.value 
            : (totalRows * itemSize.value);
         scrollHeight = contentHeight + topPadding + bottomPadding;
      }

      const maxScrollTop = Math.max(0, scrollHeight - containerHeight.value);
      
      if (maxScrollTop <= 0) {
        scrollPosition.value = 0;
      } else {
        const ratio = Math.min(1, Math.max(0, currentScrollTop / maxScrollTop));
        const maxIndex = Math.max(1, scrollbarTotal.value - scrollbarPageSize.value);
        scrollPosition.value = Math.round(ratio * maxIndex);
      }
    } else if (isFilmstripView.value) {
      // Fallback for filmstrip or other layouts (horizontal)
      const rowIndex = Math.floor(currentScrollTop / itemSize.value);
      scrollPosition.value = rowIndex * columnCount.value;
    }
}

function handleGridScroll(event: any) {
  if (event && event.target) {
    pinnedPeopleScrollTop.value = event.target.scrollTop;
    updateScrollPosition(
        event.target.scrollTop, 
        event.target.scrollHeight
    );
    // With the native grid on, the page's grid sits hidden underneath with a different layout;
    // only the native grid's own section reports may move the sidebar, or the two fight
    // (LAP-064: People flickering between sections, the wrong person selected).
    if (!nativeGridOn.value) syncPersonFromScroll(event.target.scrollTop);
    // Folders use the native section reports too; a resize of the hidden web grid
    // must not replace the selected folder with a section from its old layout.
    if (!nativeGridOn.value) syncFolderFromScroll(event.target.scrollTop);
    if (!nativeGridOn.value) rememberWebFolderPosition();
  }
}

function rememberWebFolderPosition() {
  const anchor = gridViewRef.value?.getViewportAnchor?.();
  const group = anchor && groupedTimelineGroups.value.findLast((g: any) => Number(g.rowIndex) <= anchor.rowIndex);
  if (group && !Number(group.groupId)) {
    const itemIndex = anchor.rowIndex === Number(group.rowIndex) ? null : anchor.rowIndex - Number(group.rowIndex) - 1;
    const fileIndex = itemIndex === null ? -1 : getGroupedFileIndexForRowIndex(anchor.rowIndex);
    rememberFolderPosition({ folderPath: String(group.groupId), itemIndex, within: anchor.within, fileId: fileList.value[fileIndex]?.id });
  }
}

function handleLayoutUpdate({ height }: { height: number }) {
  layoutContentHeight.value = height;
  if (gridViewRef.value) {
    updateScrollPosition(gridViewRef.value.getScrollTop(), 0);
  }
}

function markDedupSourceUpdated(requestId?: number) {
  if (requestId !== undefined && requestId !== currentContentRequestId) {
    return;
  }
  dedupSourceVersion.value += 1;
}

function handleScrollUpdate(newIndex: number) {
  scrollPosition.value = newIndex;
  
  if (!isFilmstripView.value && gridViewRef.value) {
    // Calculate ratio (0 to 1)
    const maxIndex = Math.max(1, scrollbarTotal.value - scrollbarPageSize.value);
    const ratio = Math.min(1, Math.max(0, newIndex / maxIndex));
    
    // Calculate max scroll top
    const totalRows = Math.ceil(scrollbarTotal.value / columnCount.value);
    const topPadding = 48;
    const bottomPadding = bottomChrome.value;
    
    // Use reported layout height when available; date headers also affect normal grid height.
    const contentHeight = layoutContentHeight.value > 0
      ? layoutContentHeight.value 
      : (totalRows * itemSize.value);
      
    const totalHeight = contentHeight + topPadding + bottomPadding;
    const maxScrollTop = Math.max(0, totalHeight - containerHeight.value);
    
    const newScrollTop = ratio * maxScrollTop;
    
    gridViewRef.value.scrollToPosition(newScrollTop);
    // the native grid drawn over it moves to the same place (Build 46)
    if (nativeGridOn.value) void nativeGridScrollRatio(ratio);
  } else if (gridScrollContainerRef.value) {
    // For filmstrip or other layouts, fallback to simple calculation or existing logic
    // But filmstrip uses horizontal scroll, handled differently.
    // This block might be for fallback.
    const rowIndex = Math.floor(newIndex / columnCount.value);
    const newScrollTop = rowIndex * itemSize.value;
    gridScrollContainerRef.value.scrollTop = newScrollTop;
  }
}

// Keyboard navigation actions
let keyboardRowSelectionQueue = Promise.resolve();
function selectKeyboardRow(direction: 'up' | 'down') {
  const generation = keyboardSelectionGeneration;
  keyboardRowSelectionQueue = keyboardRowSelectionQueue.then(async () => {
    if (generation !== keyboardSelectionGeneration) return;
    if (getActivePreviewMode() !== 'none' || isFilmstripView.value) return;
    const grid = gridViewRef.value;
    const currentIndex = selectedItemIndex.value;
    if (!grid || currentIndex < 0) return;
    const geometryIndex = grid.getNextItemIndex(currentIndex, direction);
    const nextIndex = geometryIndex >= 0 ? geometryIndex : Math.max(0, Math.min(
      fileList.value.length - 1,
      currentIndex + (direction === 'down' ? grid.getColumnCount() : -grid.getColumnCount()),
    ));
    if (keyboardSelectionAnchorIndex.value < 0) keyboardSelectionAnchorIndex.value = currentIndex;
    const anchorRow = grid.getItemRowIndices(keyboardSelectionAnchorIndex.value);
    const targetRow = grid.getItemRowIndices(nextIndex);
    if (!anchorRow.length || !targetRow.length) return;
    const start = Math.min(...anchorRow, ...targetRow);
    const end = Math.max(...anchorRow, ...targetRow);
    const ready = await hydrateSelectionRange(start, end);
    if (generation !== keyboardSelectionGeneration) return;
    if (!ready) {
      toast.error(t('info_panel.selection_load_failed'));
      return;
    }
    keyboardSelectionKeepsPanelClosed.value = true;
    clearLoadedSelectionFlags();
    resetSelectionSummary();
    groupSelectedCountMap.value = {};
    groupSelectedSizeMap.value = {};
    selectMode.value = true;
    for (let index = start; index <= end; index++) setItemSelected(index, true);
    selectedItemIndex.value = nextIndex;
    lastSelectedIndex.value = nextIndex;
  }).catch(error => console.error('Row selection failed:', error));
}

const keyActions = {
  ArrowDown: () => {
    if (getActivePreviewMode() !== 'none') return;
    checkUnsavedChanges(() => {
      if (gridViewRef.value) {
        if (usesGeometryNavigation.value) {
          // Use geometry-aware navigation for variable-sized layouts.
          const nextIndex = gridViewRef.value.getNextItemIndex(selectedItemIndex.value, 'down');
          selectedItemIndex.value = nextIndex !== -1 ? nextIndex : selectedItemIndex.value;
        } else {
          selectedItemIndex.value = Math.min(selectedItemIndex.value + gridViewRef.value.getColumnCount(), fileList.value.length - 1);
        }
      }
    });
  },
  ArrowUp: () => {
    if (getActivePreviewMode() !== 'none') return;
    checkUnsavedChanges(() => {
      if (gridViewRef.value) {
        if (usesGeometryNavigation.value) {
          // Use geometry-aware navigation for variable-sized layouts.
          const nextIndex = gridViewRef.value.getNextItemIndex(selectedItemIndex.value, 'up');
          selectedItemIndex.value = nextIndex !== -1 ? nextIndex : selectedItemIndex.value;
        } else {
          selectedItemIndex.value = Math.max(selectedItemIndex.value - gridViewRef.value.getColumnCount(), 0);
        }
      }
    });
  },
  Home: () => {
    checkUnsavedChanges(() => {
      selectedItemIndex.value = 0;
    });
  },
  End: () => {
    checkUnsavedChanges(() => {
      selectedItemIndex.value = fileList.value.length - 1;
    });
  },
};

function resetKeyboardRangeForNavigation(event: { shiftKey?: boolean; ctrlKey?: boolean; metaKey?: boolean; altKey?: boolean }) {
  if (event.shiftKey || event.ctrlKey || event.metaKey || event.altKey || getActivePreviewMode() !== 'none') return;
  keyboardSelectionGeneration++;
  keyboardSelectionAnchorIndex.value = -1;
  if (selectMode.value) handleSelectMode(false);
}

// Local keydown handler for navigation (prevents default browser behavior)
function handleLocalKeyDown(event: KeyboardEvent) {
  if (event.defaultPrevented) return;
  const historyAction = editHistoryAction(event);
  if (historyAction && uiStore.inputStack.length === 0 && uiStore.activePane !== 'left-sidebar') {
    const file = fileList.value[selectedItemIndex.value];
    if (file?.id) {
      event.preventDefault();
      event.stopPropagation();
      void restoreSelectedEdit(file, historyAction === 'redo');
      return;
    }
  }

  // Do not intercept editing shortcuts while typing.
  if (isEditableTarget(event.target)) return;

  // Check if there are modal dialogs
  if (uiStore.inputStack.length > 0) {
    return;
  }

  if (matchesShortcut('file.paste', event, shortcutPlatform)) {
    event.preventDefault();
    void pasteClipboardImage();
    return;
  }

  if (uiStore.activePane === 'left-sidebar') {
    return;
  }

  if (isMapVisible.value && (event.key === 'Space' || event.key === ' ')) {
    event.preventDefault();
    return;
  }

  if (event.key === 'Shift') {
    if (selectedItemIndex.value >= 0) {
      keyboardSelectionAnchorIndex.value = selectedItemIndex.value;
    }
    return;
  }

  if (selectMode.value && matchesShortcut('file.selectNone', event, shortcutPlatform)) {
    event.preventDefault();
    selectNoneInCurrentList();
    return;
  }

  if (selectMode.value && matchesShortcut('file.invertSelection', event, shortcutPlatform)) {
    event.preventDefault();
    void invertSelectionInCurrentList();
    return;
  }

  if (matchesShortcut('meta.info', event, shortcutPlatform)) {
    event.preventDefault();
    toggleInfoPanel();
    return;
  }

  if (matchesShortcut('view.close', event, shortcutPlatform)) {
    // Close Quick Preview in one step, even in fullscreen. Unmount restores
    // the native window while preserving the saved fullscreen preference.
    if (showQuickView.value) {
      event.preventDefault();
      closeQuickPreview();
      return;
    }
    // Filmstrip is an embedded layout, so Escape returns to that layout.
    const preview = getActivePreviewMediaRef();
    if (preview?.isFullScreen) {
      event.preventDefault();
      void preview.exitPreviewFullScreen();
      return;
    }
    if (selectMode.value) {
      if (selectedCount.value > 0) {
        selectNoneInCurrentList();
      } else {
        handleSelectMode(false);
      }
      event.preventDefault();
      return;
    }
    if (tempViewMode.value !== 'none') {
      exitTempViewMode();
      event.preventDefault();
      return;
    } else if (config.rightPanel.show && config.rightPanel.mode === 'dedup') {
      config.rightPanel.show = false;
      event.preventDefault();
      return;
    }
  }

  if (matchesShortcut('file.selectAll', event, shortcutPlatform)) {
    event.preventDefault();
    void selectAllInCurrentList();
    return;
  }

  const viewAction = LIBRARY_VIEW_ACTIONS.find((actionId) => matchesShortcut(actionId, event, shortcutPlatform));
  if (viewAction) {
    event.preventDefault();
    runLibraryViewAction(viewAction);
    return;
  }

  if (selectedItemIndex.value < 0 || fileList.value.length === 0) {
    return;
  }

  // Disable keyboard events during slideshow except close and toggle slideshow.
  if (
    isSlideShow.value &&
    !matchesShortcut('view.close', event, shortcutPlatform) &&
    !matchesShortcut('view.cycleBackground', event, shortcutPlatform) &&
    getMatchedViewBackground(event) === null &&
    !matchesShortcut('slideshow.toggle', event, shortcutPlatform)
  ) {
    return;
  }

  const ratingShortcut = getMatchedRating(event);
  if (ratingShortcut !== null) {
    event.preventDefault();
    if (selectMode.value && selectedCount.value === 0) return;
    if (selectMode.value) {
      void selectModeSetRatings(ratingShortcut);
    } else {
      void setSelectedFileRating(ratingShortcut);
    }
    return;
  }

  const cullingShortcut = getMatchedCulling(event);
  if (cullingShortcut !== null) {
    event.preventDefault();
    if (selectMode.value && selectedCount.value === 0) return;
    if (selectMode.value) {
      void selectModeSetCullingFlags(cullingShortcut);
    } else {
      void setSelectedFileCullingFlag(cullingShortcut);
    }
    return;
  }

  if (matchesShortcut('file.searchSimilar', event, shortcutPlatform)) {
    event.preventDefault();
    if (selectMode.value && selectedCount.value === 0) return;
    enterSimilarSearchMode(fileList.value[selectedItemIndex.value]);
    return;
  }

  if (matchesShortcut('file.openExternalApp', event, shortcutPlatform)) {
    event.preventDefault();
    if (selectMode.value && selectedCount.value === 0) return;
    void openInExternalApp();
    return;
  }

  if (matchesShortcut('file.reveal', event, shortcutPlatform)) {
    event.preventDefault();
    if (selectMode.value && selectedCount.value === 0) return;
    const file = fileList.value[selectedItemIndex.value];
    if (isRealFileItem(file)) revealPath(file.file_path);
    return;
  }

  if (getActivePreviewMode() !== 'none' && matchesShortcut('view.cycleBackground', event, shortcutPlatform)) {
    event.preventDefault();
    config.cycleViewBackground();
    void tauriEmit('settings-viewBackground-changed', config.settings.viewBackground);
    return;
  }

  const viewBackground = getMatchedViewBackground(event);
  if (getActivePreviewMode() !== 'none' && viewBackground !== null) {
    event.preventDefault();
    setPreviewViewBackground(viewBackground);
    return;
  }

  if (matchesShortcut('slideshow.toggle', event, shortcutPlatform)) {
    event.preventDefault();
    toggleLibrarySlideShow();
    return;
  }

  if (getActivePreviewMode() !== 'none' && matchesShortcut('view.zoomIn', event, shortcutPlatform)) {
    event.preventDefault();
    getActivePreviewMediaRef()?.zoomIn?.();
    return;
  }

  if (getActivePreviewMode() !== 'none' && matchesShortcut('view.zoomOut', event, shortcutPlatform)) {
    event.preventDefault();
    getActivePreviewMediaRef()?.zoomOut?.();
    return;
  }

  if (getActivePreviewMode() === 'none' && matchesShortcut('view.zoomIn', event, shortcutPlatform)) {
    if (!isContentInteractionActive()) return;
    event.preventDefault();
    if (usesColumnGrid.value) activeGridColumns.value--;
    else setGridSize(gridSize.value + 10);
    return;
  }

  if (getActivePreviewMode() === 'none' && matchesShortcut('view.zoomOut', event, shortcutPlatform)) {
    if (!isContentInteractionActive()) return;
    event.preventDefault();
    if (usesColumnGrid.value) activeGridColumns.value++;
    else setGridSize(gridSize.value - 10);
    return;
  }

  if (matchesShortcut('meta.favorite', event, shortcutPlatform)) {
    event.preventDefault();
    if (selectMode.value) {
      void toggleSelectModeFavorite();
    } else {
      void toggleFavorite();
    }
    return;
  }

  if (matchesShortcut('meta.tag', event, shortcutPlatform)) {
    event.preventDefault();
    if (selectMode.value && selectedCount.value === 0) return;
    void clickTag();
    return;
  }

  if (matchesShortcut('meta.collection', event, shortcutPlatform)) {
    event.preventDefault();
    if (selectMode.value && selectedCount.value === 0) return;
    void clickAddToCollection();
    return;
  }

  if (matchesShortcut('meta.comment', event, shortcutPlatform)) {
    event.preventDefault();
    if (selectMode.value && selectedCount.value === 0) return;
    showCommentMsgbox.value = true;
    return;
  }

  if (matchesShortcut('meta.rotate', event, shortcutPlatform)
    || matchesShortcut('meta.rotateCounterclockwise', event, shortcutPlatform)) {
    event.preventDefault();
    if (selectMode.value && selectedCount.value === 0) return;
    void rotateSelected(event.shiftKey ? -90 : 90);
    return;
  }

  if (matchesShortcut('file.moveTo', event, shortcutPlatform)) {
    event.preventDefault();
    if (selectMode.value && selectedCount.value === 0) return;
    showMoveTo.value = true;
    return;
  }

  if (matchesShortcut('file.moveToFolder', event, shortcutPlatform)) {
    event.preventDefault();
    if (selectMode.value && selectedCount.value === 0) return;
    void onMoveToFolder();
    return;
  }

  if (matchesShortcut('file.exportToFolder', event, shortcutPlatform)) {
    event.preventDefault();
    void openExportToFolder();
    return;
  }

  if (matchesShortcut('file.rename', event, shortcutPlatform)) {
    event.preventDefault();
    clickRename();
    return;
  }

  if (!isMac && matchesShortcut('view.first', event, shortcutPlatform)) {
    event.preventDefault();
    checkUnsavedChanges(() => {
      selectedItemIndex.value = 0;
    });
    return;
  }

  if (!isMac && matchesShortcut('view.last', event, shortcutPlatform)) {
    event.preventDefault();
    checkUnsavedChanges(() => {
      selectedItemIndex.value = fileList.value.length - 1;
    });
    return;
  }

  if (matchesShortcut('view.pageUp', event, shortcutPlatform) || matchesShortcut('view.pageDown', event, shortcutPlatform)) {
    if (getActivePreviewMode() === 'none') event.preventDefault();
    return; // Navigation is dispatched once through global-keydown below.
  }

  const handledKeys = ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Home', 'End', 'Enter', 'Space', ' '];

  if (!isMac) {
    handleQuickPreviewShortcut(event);
  }

  if (handledKeys.includes(event.key)) {
    event.preventDefault();
  }

  const isFilmstrip = isFilmstripView.value;
  if (event.shiftKey && !isFilmstrip && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) {
    checkUnsavedChanges(() => selectKeyboardRow(event.key === 'ArrowUp' ? 'up' : 'down'));
    return;
  }
  const selectionDirection =
    event.key === 'ArrowRight' || (isFilmstrip && event.key === 'ArrowDown')
      ? 'next'
      : event.key === 'ArrowLeft' || (isFilmstrip && event.key === 'ArrowUp')
        ? 'prev'
        : null;

  if (event.shiftKey && selectionDirection && toggleKeyboardSelection(selectionDirection)) {
    return;
  }

  if (event.key === 'ArrowRight' || (isFilmstrip && event.key === 'ArrowDown')) {
    resetKeyboardRangeForNavigation(event);
    requestNavigate('next');
  } else if (event.key === 'ArrowLeft' || (isFilmstrip && event.key === 'ArrowUp')) {
    resetKeyboardRangeForNavigation(event);
    requestNavigate('prev');
  }
}

function handleQuickPreviewShortcut(event: { key: string; code?: string }): boolean {
  if (!matchesShortcut('view.quickPreview', event, shortcutPlatform)) {
    return false;
  }

  if (event.key !== 'Space' && event.key !== ' ') {
    return false;
  }

  if (getActivePreviewMode() === 'quick-view') {
    if (fileList.value[selectedItemIndex.value]?.file_type === 2) {
      getActivePreviewMediaRef()?.togglePlay?.();
    } else {
      quickViewZoomFit.value = !quickViewZoomFit.value;
    }
  } else if (getActivePreviewMode() === 'filmstrip') {
    filmStripZoomFit.value = !filmStripZoomFit.value;
  } else if (!isFilmstripView.value) {
    showQuickView.value = true;
    quickViewZoomFit.value = true;
  }

  return true;
}

function handleLocalKeyUp(event: KeyboardEvent) {
  if (event.key === 'Shift') {
    keyboardSelectionAnchorIndex.value = -1;
  }
}

function isContentInteractionActive() {
  return isContentHovered.value && !uiStore.mapActive;
}

function activateContentPane(event?: Event) {
  uiStore.setActivePane('content');
  // Don't steal focus from an editable field: this mousedown.capture runs before the field's own
  // handlers, so focusing contentRoot would blur it (e.g. abort FileInfo's rename on a mere click).
  const target = event?.target as HTMLElement | null;
  if (target?.closest?.('input, textarea, [contenteditable="true"]')) return;
  contentRootRef.value?.focus({ preventScroll: true });
}

function restoreOpenPreviewFocus() {
  if (uiStore.inputStack.length > 0) return;
  activateContentPane();
}

function handleContentWheel(event: WheelEvent) {
  if (!event.ctrlKey) return;
  if (getActivePreviewMode() !== 'none') return;
  if (!isContentInteractionActive()) return;

  event.preventDefault();
  event.stopPropagation();
  stepGridZoom(event.deltaY < 0);
}

// One Ctrl+wheel detent: a column fewer (bigger tiles) or more. The stored setting changes, so the
// next launch opens at this size.
function stepGridZoom(zoomIn: boolean) {
  if (usesColumnGrid.value) activeGridColumns.value += zoomIn ? -1 : 1;
  else setGridSize(gridSize.value + (zoomIn ? 10 : -10));
}

function isTextInputFocused() {
  return isEditableTarget(document.activeElement);
}

// Global keydown handler (from Tauri)
async function restoreSelectedEdit(file: any, redo: boolean) {
  let doc: any;
  try { doc = JSON.parse(file.edits || '{}'); } catch { return; }
  if (!(redo ? doc.redo : doc.history)?.length) return;
  try {
    file.edits = await restoreImageRecipe(file.id, false, redo);
    clearCachedThumbnailDataUrl(file.id);
    clearPreviewPreloadCache(file.file_path);
    uiStore.updateFileVersion(file.file_path);
    file.thumbnail = getLapUrl(file.id, true, config.settings.thumbnailSize, Number(file.modified_at || 0), file.edits);
    await syncFileMetaToImageViewer(file.id, { edits: file.edits });
  } catch (error) { console.error('Failed to restore image edit:', error); }
}

const handleKeyDown = (e: any) => {
  if (uiStore.activePane === 'left-sidebar') {
    return;
  }

  if (isTextInputFocused()) {
    return;
  }

  if (uiStore.inputStack.length > 0) {
    return;
  }

  const event = e.payload;
  const { key } = event;

  if (matchesShortcut('view.pageUp', event, shortcutPlatform) || matchesShortcut('view.pageDown', event, shortcutPlatform)) {
    if (getActivePreviewMode() !== 'none' || isSlideShow.value || selectedItemIndex.value < 0) return;
    checkUnsavedChanges(() => {
      const direction = matchesShortcut('view.pageUp', event, shortcutPlatform) ? 'up' : 'down';
      const nextIndex = gridViewRef.value?.getNextItemIndex(selectedItemIndex.value, direction, true);
      if (nextIndex !== undefined && nextIndex >= 0) selectedItemIndex.value = nextIndex;
    });
    return;
  }

  if (isMapVisible.value && (key === 'Space' || key === ' ')) {
    return;
  }

  // Disable global shortcuts during slideshow except close for safety.
  if (isSlideShow.value && !matchesShortcut('view.close', event, shortcutPlatform)) {
    return;
  }

  // GridView prevents Space's default behavior before Content's window listener on macOS,
  // so Quick Preview uses the App capture/global channel there.
  if (isMac && handleQuickPreviewShortcut(event)) {
    return;
  }

  if (matchesShortcut('file.openNewWindow', event, shortcutPlatform)) {
    if (selectMode.value && selectedCount.value === 0) return;
    openImageViewer(selectedItemIndex.value, true);
  } else if (
    isMac &&
    selectedItemIndex.value >= 0 &&
    selectedItemIndex.value < fileList.value.length &&
    fileList.value.length > 0 &&
    matchesShortcut('file.rename', event, shortcutPlatform)
  ) {
    // GridView may consume Enter before Content's DOM keydown handler on macOS.
    // Handle the shortcut in the capture/global channel as a fallback.
    clickRename();
  } else if (matchesShortcut('file.copy', event, shortcutPlatform)) {
    if (selectMode.value && selectedCount.value === 0) return;
    void clickCopyImages(fileList.value[selectedItemIndex.value]);
  // macOS handles Cmd+Arrow in App's capture listener before the content DOM handler.
  } else if (isMac && matchesShortcut('view.first', event, shortcutPlatform)) {
    keyActions.Home();
  } else if (isMac && matchesShortcut('view.last', event, shortcutPlatform)) {
    keyActions.End();
  } else if (matchesShortcut('file.editImage', event, shortcutPlatform)) {
    if (selectMode.value && selectedCount.value === 0) return;
    const file = fileList.value[selectedItemIndex.value];
    if (file && (file.file_type === 1 || file.file_type === 3)) {
      void openImageEditor(selectedItemIndex.value);
    } else if (file && key === 'Enter' && !showQuickView.value && !isFilmstripView.value) {
      // A video has no editor: Enter previews it, as double-click does.
      showQuickView.value = true;
      quickViewZoomFit.value = true;
    }
  } else if (matchesShortcut('file.trash', event, shortcutPlatform)) {
    if (selectMode.value && selectedCount.value === 0) return;
    openTrashMsgbox();
  } else if (key === 'ArrowUp' || key === 'ArrowDown') {
    // Shift+vertical selection is dispatched once through the DOM handler.
    if (event.shiftKey && !isFilmstripView.value) return;
    resetKeyboardRangeForNavigation(event);
    (keyActions as any)[key]();
  }
};

// --- Indexing Logic ---
let unlistenIndexProgress: (() => void) | undefined;
let unlistenIndexFinished: (() => void) | undefined;
let unlistenThumbnailReady: (() => void) | undefined;
let unlistenTriggerNextAlbum: (() => void) | undefined;
let unlistenRefreshContent: (() => void) | undefined;
let unlistenTriggerPictureHide: (() => void) | undefined;
let unlistenTriggerPictureUnhide: (() => void) | undefined;
let unlistenTriggerAdjustDate: (() => void) | undefined;
let unlistenTriggerCreateCollage: (() => void) | undefined;
let unlistenTriggerExportToFolder: (() => void) | undefined;
let unlistenTriggerShortcut: (() => void) | undefined;
let unlistenTriggerMakePoster: (() => void) | undefined;
let unlistenTriggerToggleHiddenPictures: (() => void) | undefined;
let unlistenFilesDeleted: (() => void) | undefined;
let unlistenAlbumUpdated: (() => void) | undefined;
const showIndexRecoveryMsgbox = ref(false);
const recoverySkipFilePath = ref('');  // local: file path from crash trace
const indexRecoveryTitle = computed(() => localeMsg.value.search.index.recovery.title);
const indexRecoveryOkText = computed(() => localeMsg.value.search.index.recovery.continue);
const indexRecoverySkipLabel = computed(() => localeMsg.value.search.index.recovery.skip_once);
const indexRecoveryFileLabel = computed(() => localeMsg.value.search.index.recovery.file_label);
const indexRecoveryMessage = computed(() => {
  return localeMsg.value.search.index.recovery.message;
});

// Albums only enter the queue through explicit user actions (add folder, rescan,
// Folder Manager scan), so the queue is processed even when "Process library in
// background" is off; that setting gates only automatic work (AI, mtime sync,
// embeddings), which the backend still skips for these manual scans.
async function processNextAlbum(skipFilePath: string | null = null, skipRecoveryCheck = false) {
  if (libConfig.index.albumQueue.length > 0) {
    const albumId = libConfig.index.albumQueue[0];
    // Hide the previous scan's completed progress before awaiting album lookup.
    scanProgressSession.value++;
    libConfig.index.phase = 'complete';
    const album = await getAlbum(albumId);
    if (album) {
      // Check for crash recovery: if trace file exists and matches this album
      if (!skipFilePath && !skipRecoveryCheck) {
        const recoveryInfo = await getIndexRecoveryInfo();
        if (recoveryInfo && Number(recoveryInfo.album_id) === Number(albumId)) {
          recoverySkipFilePath.value = String(recoveryInfo.file_path || '');
          libConfig.index.status = 2;
          showIndexRecoveryMsgbox.value = true;
          return;
        }
      }
      libConfig.index.status = 1;
      libConfig.index.pausedAlbumIds = (libConfig.index.pausedAlbumIds as any[]).filter(
        id => Number(id) !== Number(albumId)
      );
      libConfig.index.albumName = album.name;
      libConfig.index.phase = 'discovering';
      libConfig.index.discovered = 0;
      libConfig.index.processed = 0;
      libConfig.index.searchReady = 0;
      libConfig.index.indexed = 0;
      libConfig.index.total = 0;
      libConfig.index.searchTotal = 0;
      libConfig.index.failed = 0;
      await indexAlbum(albumId, skipFilePath || null, true);
    } else {
      // album not found (maybe deleted), remove from queue and process next
      libConfig.index.albumQueue.shift();
      processNextAlbum();
    }
  } else {
    if (libConfig.index.status !== 2) {
      libConfig.index.status = 0;
    }
  }
}

// Check if current album is being indexed
const isIndexing = computed(() => {
  return config.main.sidebarIndex === SIDEBAR.ALBUM &&
         libConfig.activePane !== 'collection' &&
         !!libConfig.album.id && libConfig.album.id > 0 && // Valid album
         Number(libConfig.index.albumQueue[0] || 0) === Number(libConfig.album.id) &&
         Number(libConfig.index.status || 0) !== 2;
});

const isAnyIndexing = computed(() =>
  libConfig.index.albumQueue.length > 0 && Number(libConfig.index.status || 0) !== 2
);

// LAP-064: the scan's latest photo for the bottom-right card (any album being scanned, as in
// Picasa); it stays a moment after the scan ends, then slides away.
const scanPreview = ref({ fileId: 0, name: '', folder: '', folderPath: '', src: '', processed: 0, total: 0 });
const scanPreviewLinger = ref(false);
let scanPreviewTimer: ReturnType<typeof setTimeout> | null = null;
const scanPreviewShown = computed(() => scanPreview.value.fileId > 0 && (isAnyIndexing.value || scanPreviewLinger.value));
function noteScanPreview(payload: any) {
  const fileId = Number(payload?.latest_file_id || 0);
  const processed = Number(payload?.processed || payload?.current || 0), total = Number(payload?.total || 0);
  if (fileId <= 0) { if (scanPreview.value.fileId > 0) scanPreview.value = { ...scanPreview.value, processed, total }; return; }
  const folderPath = String(payload?.latest_folder || '');
  scanPreview.value = {
    fileId, name: String(payload?.latest_name || ''), folderPath,
    folder: folderPath.split(/[\\/]/).filter(Boolean).pop() || folderPath,
    src: fileId === scanPreview.value.fileId ? scanPreview.value.src : getThumbUrl(fileId),
    processed, total,
  };
}
watch(isAnyIndexing, (scanning) => {
  if (scanPreviewTimer) clearTimeout(scanPreviewTimer);
  if (scanning) { scanPreviewLinger.value = false; return; }
  scanPreviewLinger.value = true;
  scanPreviewTimer = setTimeout(() => {
    scanPreviewLinger.value = false;
    scanPreview.value = { fileId: 0, name: '', folder: '', folderPath: '', src: '', processed: 0, total: 0 };
  }, 1500);
});

const isScanStreamingMode = computed(() =>
  isIndexing.value &&
  config.main.sidebarIndex === SIDEBAR.ALBUM &&
  Boolean(libConfig.album.selected)
);

// When scanning starts, close panels and multi-select which rely on a stable file list.
watch(isScanStreamingMode, (streaming) => {
  if (streaming) {
    config.rightPanel.show = false;
    if (selectMode.value) selectMode.value = false;
  }
  if (groupedModeActive.value || effectiveGroupBy.value > 0) {
    updateContent();
  }
});

const isAlbumPaused = (albumId: number | null | undefined) =>
  (libConfig.index.pausedAlbumIds as any[]).some(id => Number(id) === Number(albumId || 0));
const syncIndexStatus = () => {
  if ((libConfig.index.albumQueue as any[]).length > 0) {
    libConfig.index.status = 1;
  } else if ((libConfig.index.pausedAlbumIds as any[]).length > 0) {
    libConfig.index.status = 2;
  } else {
    libConfig.index.status = 0;
  }
};

const isRecoveryInProgress = ref(false);

const confirmIndexRecoveryContinue = async (shouldSkip = false) => {
  showIndexRecoveryMsgbox.value = false;
  const skipFilePath = shouldSkip ? recoverySkipFilePath.value : null;
  recoverySkipFilePath.value = '';
  await clearIndexRecoveryInfo();  // delete trace file first to prevent re-detection
  isRecoveryInProgress.value = true;
  await processNextAlbum(skipFilePath, true);
  isRecoveryInProgress.value = false;
};

const cancelIndexRecovery = () => {
  showIndexRecoveryMsgbox.value = false;
  libConfig.index.status = 2;
};
const activeScanningAlbumId = computed(() => Number(libConfig.index.albumQueue[0] || 0));
const suppressNextIndexingIdleRefresh = ref(false);
const selectedAlbumIdForStatusBar = computed(() => Number(libConfig.album.id || 0));
const handleToggleScan = () => {
  if (selectedAlbumIdForStatusBar.value) {
    tauriEmit('album-toggle-index', { id: selectedAlbumIdForStatusBar.value });
  }
};
const selectedAlbumScanState = computed(() => getAlbumScanState({
  albumId: selectedAlbumIdForStatusBar.value,
  albumQueue: libConfig.index.albumQueue as any[],
  pausedAlbumIds: libConfig.index.pausedAlbumIds as any[],
  status: Number(libConfig.index.status || 0),
}));
const selectedAlbumScanIcon = computed(() => getAlbumScanIcon(selectedAlbumScanState.value));
const selectedAlbumScanAnimating = computed(() => shouldAnimateAlbumScanIcon(selectedAlbumScanState.value));
const isOtherTabScanning = computed(() =>
  config.main.sidebarIndex !== SIDEBAR.ALBUM &&
  (libConfig.index.albumQueue as any[]).length > 0 &&
  Number(libConfig.index.status || 0) !== 2
);
const showBackgroundScanningIcon = computed(() =>
  selectedAlbumScanState.value === 'complete' &&
  (libConfig.index.albumQueue as any[]).length > 0 &&
  Number(libConfig.index.status || 0) !== 2
);

const statusBarScanMode = computed<'none' | 'current' | 'waiting' | 'background' | 'paused'>(() => {
  if (config.main.sidebarIndex === SIDEBAR.ALBUM) {
    if (selectedAlbumScanState.value === 'scanning') return 'current';
    if (selectedAlbumScanState.value === 'queued') return 'waiting';
    if (selectedAlbumScanState.value === 'paused') return 'paused';
    if (showBackgroundScanningIcon.value) return 'background';
    return 'none';
  }
  if (isOtherTabScanning.value) return 'background';
  return 'none';
});

const statusBarShowUpdateIcon = computed(() =>
  selectedAlbumScanIcon.value !== 'none' || statusBarScanMode.value === 'background'
);
const statusBarUpdateIcon = computed<'update' | 'dot'>(() =>
  statusBarScanMode.value === 'background' ? 'update' : selectedAlbumScanIcon.value === 'dot' ? 'dot' : 'update'
);
const statusBarIsUpdateAnimating = computed(() =>
  statusBarScanMode.value === 'background' || selectedAlbumScanAnimating.value
);

const statusBarScanText = computed(() => {
  const discovered = Number(libConfig.index.discovered || 0).toLocaleString();
  const processed = Number(libConfig.index.processed || libConfig.index.indexed || 0).toLocaleString();
  const searchReady = Number(libConfig.index.searchReady || 0).toLocaleString();
  const total = Number(libConfig.index.total || 0).toLocaleString();
  const searchTotal = Number(libConfig.index.searchTotal || 0).toLocaleString();
  const phase = String(libConfig.index.phase || 'discovering');

  if (statusBarScanMode.value === 'waiting') {
    return localeMsg.value.search.index.wait_index || 'Wait for scan...';
  }
  if (statusBarScanMode.value === 'paused') {
    return localeMsg.value.search.index.paused || 'Scan paused';
  }
  if (statusBarScanMode.value !== 'current') return '';

  if (phase === 'preparing_previews') {
    return (localeMsg.value.search.index.preparing_previews || 'Generating previews... {count} / {total}')
      .replace('{count}', processed)
      .replace('{total}', total);
  }
  if (phase === 'preparing_search') {
    return (localeMsg.value.search.index.preparing_search || 'Preparing search... {count} / {total}')
      .replace('{count}', searchReady)
      .replace('{total}', searchTotal);
  }
  if (phase === 'complete') {
    if (Number(libConfig.index.failed || 0) > 0) {
      return (localeMsg.value.search.index.complete_with_issues || 'Scan complete with {count} issues')
        .replace('{count}', Number(libConfig.index.failed || 0).toLocaleString());
    }
    return localeMsg.value.search.index.complete || 'Scan complete';
  }

  return (localeMsg.value.search.index.discovering || 'Scanning library... {count} / {total}')
    .replace('{count}', discovered)
    .replace('{total}', total);
});

const topProgressPercent = computed(() => {
  const phase = String(libConfig.index.phase || 'discovering');
  const total = Number(libConfig.index.total || 0);
  const discovered = Number(libConfig.index.discovered || 0);
  const processed = Number(libConfig.index.processed || 0);
  const searchReady = Number(libConfig.index.searchReady || 0);
  const searchTotal = Number(libConfig.index.searchTotal || 0);
  const ratio = (current: number, max: number) => max > 0
    ? Math.min(1, Math.max(0, current / max))
    : 0;

  if (phase === 'preparing_previews') {
    return 46 + Math.round(ratio(processed, total) * 44);
  }
  if (phase === 'preparing_search') {
    return 91 + Math.round(ratio(searchReady, searchTotal) * 8);
  }
  return Math.max(1, Math.round(ratio(discovered, total) * 45));
});

const showTopProgressBar = computed(() =>
  Number(libConfig.index.status) === 1 &&
  (libConfig.index.albumQueue as any[]).length > 0 &&
  String(libConfig.index.phase || '') !== 'complete'
);

function buildScanStreamQueryParams() {
  return {
    searchFileType: 0,
    sortType: 9, // internal sort: by id asc (insert/scan order)
    sortOrder: 0,
    searchFileName: "",
    searchAllSubfolders: libConfig.album.folderPath || "",
    searchFolder: "",
    startDate: 0,
    endDate: 0,
    calendarSort: 0,
    folderSort: 0,
    categorySort: 0,
    make: "",
    model: "",
    lensMake: "",
    lensModel: "",
    locationAdmin1: "",
    locationName: "",
    isFavorite: false,
    rating: -1,
    tagId: 0,
    tagGroupId: 0,
    personId: 0,
  };
}

async function syncScanStreamingTitle(albumId: number) {
  const album = await getAlbum(albumId);
  if (
    isScanStreamingMode.value &&
    Number(libConfig.album.id) === Number(albumId) &&
    album
  ) {
    contentTitle.value = album.name;
  }
}

function enterScanStreamingMode(albumId: number) {
  scanStreamAlbumId.value = albumId;
  void syncScanStreamingTitle(albumId);
  clearSelectionForFileListUpdate();
  clearContentRows();
  totalFileCount.value = 0;
  totalFileSize.value = 0;
  selectedItemIndex.value = -1;
  isLoading.value = false;
  hasLoadedInitialResult.value = true;
  contentReady.value = true;
  currentQuerySource.value = 'query';
  currentSmartQueryParams.value = null;
  currentCollectionId.value = null;
  currentSearchFileIds.value = [];
  currentQueryParams.value = buildScanStreamQueryParams();
  timelineData.value = [];
  lastVisibleRange = { start: -1, end: -1 };
  visibleRangeSeqId++;
  markDedupSourceUpdated();
}

async function pullScanStreamingDelta(albumId: number, current: number) {
  if (!isScanStreamingMode.value || Number(libConfig.album.id) !== Number(albumId)) {
    return;
  }

  if (scanStreamAlbumId.value !== albumId) {
    enterScanStreamingMode(albumId);
  }

  const targetCount = Math.max(0, Number(current || 0));
  const offset = fileList.value.length;
  const gap = targetCount - offset;
  if (gap <= 0) return;

  for (let i = 0; i < gap; i++) {
    const idx = offset + i;
    fileList.value.push({
      id: `scan-ph-${albumId}-${idx}`,
      isPlaceholder: true,
      name: '',
      size: 0,
      isSelected: false,
      rotate: 0,
    });
  }

  totalFileCount.value = fileList.value.length;
  const startIndex = lastVisibleRange.start >= 0 ? lastVisibleRange.start : 0;
  const endIndex =
    lastVisibleRange.end > startIndex
      ? lastVisibleRange.end
      : Math.min(fileList.value.length, selectionChunkSize.value);
  queueScanVisiblePrefetch(startIndex, endIndex);
  markDedupSourceUpdated();
}

function queueScanVisiblePrefetch(startIndex: number, endIndex: number) {
  const buffer = 200;
  scanVisiblePrefetchStart.value = startIndex - buffer;
  scanVisiblePrefetchEnd.value = endIndex + buffer;

  if (scanVisiblePrefetchTimer) return;
  scanVisiblePrefetchTimer = setTimeout(() => {
    scanVisiblePrefetchTimer = null;
    fetchDataRange(scanVisiblePrefetchStart.value, scanVisiblePrefetchEnd.value);
  }, 80);
}

async function scheduleScanStreamingPull(albumId: number, current: number) {
  if (scanStreamRequestInFlight.value) {
    scanStreamPullPending.value = true;
    return;
  }

  scanStreamRequestInFlight.value = true;
  try {
    await pullScanStreamingDelta(albumId, current);
  } finally {
    scanStreamRequestInFlight.value = false;
    if (scanStreamPullPending.value) {
      scanStreamPullPending.value = false;
      await scheduleScanStreamingPull(albumId, libConfig.index.discovered);
    }
  }
}

function queueScanStreamingPull(albumId: number, current: number) {
  scanStreamQueuedAlbumId.value = albumId;
  scanStreamQueuedIndexed.value = Math.max(scanStreamQueuedIndexed.value, Number(current || 0));

  if (scanStreamFlushTimer) return;
  scanStreamFlushTimer = setTimeout(async () => {
    scanStreamFlushTimer = null;
    const queuedAlbumId = scanStreamQueuedAlbumId.value;
    const queuedIndexed = scanStreamQueuedIndexed.value;
    scanStreamQueuedAlbumId.value = null;
    scanStreamQueuedIndexed.value = 0;

    if (!queuedAlbumId || queuedIndexed < 0) return;
    await scheduleScanStreamingPull(queuedAlbumId, queuedIndexed);

    const currentAlbumId = Number(libConfig.album.id || 0);
    if (
      isScanStreamingMode.value &&
      currentAlbumId > 0 &&
      Number(libConfig.index.albumQueue[0] || 0) === currentAlbumId &&
      Number(libConfig.index.discovered || 0) > fileList.value.length
    ) {
      queueScanStreamingPull(currentAlbumId, Number(libConfig.index.discovered || 0));
    }
  }, 300);
}

function restoreScrollAfterRefresh() {
  const scrollTop = pendingRestoreScrollTop.value;
  if (scrollTop === null) return;
  nextTick(() => {
    if (gridViewRef.value) {
      const section = pendingRestorePersonAnchor && peopleSectionOf(pendingRestorePersonAnchor.personId);
      const top = section && gridViewRef.value.getRowTop(Number(section.rowIndex));
      gridViewRef.value.scrollToPosition(
        typeof top === 'number' && top >= 0 && pendingRestorePersonAnchor
          ? top + pendingRestorePersonAnchor.offset : scrollTop,
      );
    }
    pendingRestorePersonAnchor = null;
    pendingKeepPeopleRows = false;
    pendingRestoreScrollTop.value = null;
  });
}

watch(isIndexing, (val) => {
  if (!val) {
    if (suppressNextIndexingIdleRefresh.value) {
      suppressNextIndexingIdleRefresh.value = false;
      return;
    }
    updateContent();
  }
});

watch(
  () => [config.main.sidebarIndex, libConfig.activePane, libConfig.album.id, isAnyIndexing.value],
  () => {
    if (!isScanStreamingMode.value) {
      scanStreamAlbumId.value = null;
      scanStreamPullPending.value = false;
      scanStreamQueuedAlbumId.value = null;
      scanStreamQueuedIndexed.value = 0;
      if (scanStreamFlushTimer) {
        clearTimeout(scanStreamFlushTimer);
        scanStreamFlushTimer = null;
      }
      if (scanVisiblePrefetchTimer) {
        clearTimeout(scanVisiblePrefetchTimer);
        scanVisiblePrefetchTimer = null;
      }
    }
  }
);

watch(
  () => [config.main.sidebarIndex, libConfig.activePane, libConfig.album.id, activeScanningAlbumId.value],
  ([sidebarIndex, activePane, albumId, activeId]) => {
    const targetAlbumId = Number(activeId || 0);
    if (
      sidebarIndex === SIDEBAR.ALBUM &&
      activePane !== 'collection' &&
      Number(albumId || 0) > 0 &&
      Number(albumId || 0) === targetAlbumId &&
      targetAlbumId > 0 &&
      // Scrolling the Folders view into a scanning album's folders must not swap the
      // grid for the scan stream; only a selected album root streams.
      (libConfig.album.selected || !isFoldersAllView.value)
    ) {
      // Re-entering album tab should immediately sync placeholder length
      // to current indexed count, instead of waiting for next progress tick.
      if (scanStreamAlbumId.value !== targetAlbumId) {
        enterScanStreamingMode(targetAlbumId);
      }
      queueScanStreamingPull(targetAlbumId, Number(libConfig.index.discovered || 0));
    }
  }
);

watch(
  () => [libConfig.index.discovered, libConfig.album.id, config.main.sidebarIndex, libConfig.activePane, libConfig.album.selected],
  ([discovered, albumId, sidebarIndex, activePane, selected]) => {
    if (
      sidebarIndex === SIDEBAR.ALBUM &&
      activePane !== 'collection' &&
      Number(albumId) > 0 &&
      Number(libConfig.index.albumQueue[0] || 0) === Number(albumId) &&
      Number(discovered || 0) >= 0
    ) {
      queueScanStreamingPull(Number(albumId), Number(discovered || 0));
    }
  },
  { immediate: true }
);

// Cancel indexing for current album
async function cancelIndexing() {
  const albumId = libConfig.album.id;
  const index = normalizedAlbumQueue.value.findIndex(id => id === Number(albumId || 0));
  if (index === -1) return;

  showIndexRecoveryMsgbox.value = false;

  if (index === 0) {
      libConfig.index.albumQueue.shift();
      await cancelIndexingApi(albumId);
      if (!isAlbumPaused(albumId)) {
        (libConfig.index.pausedAlbumIds as any[]).push(Number(albumId || 0));
      }
      if (libConfig.index.albumQueue.length > 0) {
        syncIndexStatus();
        setTimeout(() => {
          processNextAlbum();
        }, 1000);
      } else {
        syncIndexStatus();
      }
  } else {
    libConfig.index.albumQueue.splice(index, 1);
    if (!isAlbumPaused(albumId)) {
      (libConfig.index.pausedAlbumIds as any[]).push(Number(albumId || 0));
    }
    syncIndexStatus();
  }
}

onMounted( async() => {
  const appConfig = await getAppConfig();
  pendingInitialSelectedIndex = Number(appConfig?.last_selected_item_index ?? -1);
  hasRestoredInitialSelection = false;
  void setShowHiddenPictures(Boolean(config.settings.showHiddenPictures));

  window.addEventListener('keydown', handleLocalKeyDown);
  window.addEventListener(PREVIEW_WINDOW_FOCUS_RESTORED, restoreOpenPreviewFocus);
  window.addEventListener('keyup', handleLocalKeyUp);
  unlistenKeydown = await listen('global-keydown', handleKeyDown);

  unlistenLibraryTotalRefreshed = await listen('library-total-refreshed', (event: any) => {
    if (event?.payload?.source === 'content' || event?.payload?.source === 'folder-watch') return;
    if (isScanStreamingMode.value) return;
    if (config.main.sidebarIndex === SIDEBAR.ALBUM) {
      pendingInitialSelectedIndex = selectedItemIndex.value;
      hasRestoredInitialSelection = false;
      updateContent(true);
    }
  });
  unlistenFolderMtimeSynced = await listen('folder-mtime-synced', (event: any) => {
    if (event?.payload?.source === 'content') return;
    if (isScanStreamingMode.value) return;
    void loadFolderSections(true);
    if (gridViewRef.value) {
      pendingRestoreScrollTop.value = gridViewRef.value.getScrollTop();
    }
    if ((isPeopleAllView.value && isPeopleAllLoaded()) || (isFoldersAllView.value && isFoldersAllLoaded())) {
      pendingKeepPeopleRows = true;
    }
    pendingInitialSelectedIndex = selectedItemIndex.value;
    hasRestoredInitialSelection = false;
    // LAP-045: the native grid re-reads its rows in place at once, keeping its scroll and the
    // pictures it has decoded; the page's reload below brings the page's own list up to date.
    if (nativeGridOn.value) void nativeGridRefresh();
    void updateContent(true);
  });
  unlistenImportFilesAdded = await listen('import-files-added', (event: any) => {
    void refreshImportedAlbumContent(Number(event.payload?.albumId || 0));
  });
  unlistenPasteClipboard = await listen('paste-clipboard-to-folder', (event: any) => {
    const albumId = Number(event.payload?.albumId || 0);
    const folderPath = String(event.payload?.folderPath || '');
    if (albumId > 0 && folderPath) {
      void pasteClipboardImage({ albumId, folderPath });
    }
  });
  unlistenExternalSearch = await listen('external-search', (event) => applyExternalSearch(event.payload));
  try { applyExternalSearch(await invoke('take_external_search')); }
  catch (error) { console.error('External search handoff:', error); }

  // Drag-drop file import. Tauri native drag/drop is disabled so internal
  // HTML5 drag interactions (e.g. sortable lists) keep their drop events.
  domDragEnter = (e: DragEvent) => {
    if (isInternalReorderActive()) {
      clearDropOverlay();
      return;
    }
    if (!hasExternalDragIntent(e)) return;
    e.preventDefault();
    if (acceptDrops.value) {
      dragOverCount.value++;
      isDragOver.value = true;
    }
  };
  domDragLeave = (e: DragEvent) => {
    if (isInternalReorderActive()) {
      clearDropOverlay();
      return;
    }
    if (!hasExternalDragIntent(e)) return;
    e.preventDefault();
    dragOverCount.value = Math.max(0, dragOverCount.value - 1);
    if (dragOverCount.value === 0) isDragOver.value = false;
  };
  domDragOver = (e: DragEvent) => {
    if (isInternalReorderActive()) {
      clearDropOverlay();
      return;
    }
    if (!hasExternalDragIntent(e)) return;
    e.preventDefault();
  };
  domDrop = async (e: DragEvent) => {
    if (isInternalReorderActive() || isContentInternalDrag.value) {
      clearDropOverlay();
      clearContentInternalDrag();
      return;
    }
    if (!hasExternalDomDrop(e)) {
      clearDropOverlay();
      return;
    }
    e.preventDefault();
    clearDropOverlay();
    if (!acceptDrops.value) {
      showDropWarning.value = true;
      return;
    }
    const dt = e.dataTransfer;
    if (!dt) return;
    const droppedFiles = Array.from(dt.files);
    const droppedUris = getExternalDropUris(dt);
    const nativeDragPayloadPromise = isMac
      ? getDragPayload() as Promise<{ filePaths?: string[]; url?: string | null }>
      : Promise.resolve(null);
    const destination = await resolveCurrentAlbumImportDestination();
    if (!destination) return;
    const nativeDragPayload = await nativeDragPayloadPromise;
    const { albumId, folderId, folderPath } = destination;

    let imported = 0;
    const filePaths = [
      ...getExternalFileDropPaths(droppedUris),
      ...(nativeDragPayload?.filePaths || []),
    ];
    for (const filePath of [...new Set(filePaths)]) {
      const file = await importFile(filePath, folderId, folderPath);
      if (file) imported++;
    }
    if (imported > 0) {
      await refreshImportedFiles(albumId);
      toast.success(t('msgbox.drop_import.success', { count: imported }));
      return;
    }

    if (droppedFiles.length > 0) {
      const MAX_FILE_SIZE = 200 * 1024 * 1024; // 200 MB
      const extRE = /\.(\w+)$/i;
      imported = 0;
      for (const file of droppedFiles) {
        if (!extRE.test(file.name) || file.size <= 0 || file.size > MAX_FILE_SIZE) continue;
        try {
          const buf = await file.arrayBuffer();
          if (buf.byteLength === 0) continue;
          const bytes = Array.from(new Uint8Array(buf));
          const result = await importFileBytes(bytes, file.name, folderId, folderPath);
          if (result) imported++;
        } catch (err) {
          console.error('Failed to import file via bytes:', file.name, err);
        }
      }
      if (imported > 0) {
        await refreshImportedFiles(albumId);
        toast.success(t('msgbox.drop_import.success', { count: imported }));
        return;
      }
      // Fall through to URL handling — some browsers provide both
      // file-like items and text/uri-list.
    }

    const urls = [
      ...getExternalHttpDropUrls(droppedUris),
      ...(nativeDragPayload?.url ? [nativeDragPayload.url] : []),
    ];
    if (urls.length > 0) {
      void handleDropUrls([...new Set(urls)], destination);
      return;
    }
    toast.warning(t('msgbox.drop_import.no_files'));
  };
  domDragEnd = () => clearDropOverlay();
  document.addEventListener('dragenter', domDragEnter);
  document.addEventListener('dragleave', domDragLeave);
  document.addEventListener('dragover', domDragOver);
  document.addEventListener('dragend', domDragEnd);
  document.addEventListener('drop', domDrop);

  unlistenImageViewer = await listen('message-from-image-viewer', async (event) => {
    const { message } = event.payload as any;
    switch (message) {
      case 'request-file-at-index':
        const requestIndex = (event.payload as any).index;
        const requestedPane = String((event.payload as any).pane || 'left');
        const pane = ['left', 'right', 'bottomLeft', 'bottomRight'].includes(requestedPane)
          ? requestedPane
          : 'left';
        const session = imageViewerSession.value;
        if (session.mode === 'normal') {
          if (!isRealFileItem(fileList.value[requestIndex])) {
            ensureGroupedFileAtIndex(requestIndex);
          }
          if (!isRealFileItem(fileList.value[requestIndex])) {
            await fetchDataRange(requestIndex, requestIndex + 2);
          }
          // Reflect the viewer's navigation in the main-window selection so the
          // grid highlight/scroll follows the image being viewed.
          if (pane === 'left' && selectedItemIndex.value !== requestIndex) {
            suppressImageViewerSync = true;
            selectedItemIndex.value = requestIndex;
            void nextTick(() => { suppressImageViewerSync = false; });
          }
        }
        const viewerFiles = session.mode === 'compare' ? session.files : fileList.value;
        const file = viewerFiles[requestIndex];
        if (isRealFileItem(file)) {
           const imageWindow = await WebviewWindow.getByLabel('imageviewer');
           if (imageWindow) {
             imageWindow.emit('update-img', {
               fileId: file.id,
               fileIndex: requestIndex,
               fileCount: viewerFiles.length,
               nextFilePath: (() => {
                 const next = viewerFiles[requestIndex + 1];
                 return next && !next.isPlaceholder && next.file_type === 1 ? next.file_path : '';
               })(),
               pane,
             });
           }
        }
        break;
      case 'update-file-meta':
        const targetFileId = Number((event.payload as any).fileId);
        const changes = (event.payload as any).changes || {};
        if (targetFileId > 0) {
          const index = fileList.value.findIndex(file => file.id === targetFileId);
          if (index !== -1) {
            Object.assign(fileList.value[index], changes);
          }
          if (changes.culling_flag !== undefined || changes.cullingFlag !== undefined) {
            void tauriEmit('culling-status-updated', { fileIds: [targetFileId], cullingFlag: changes.culling_flag ?? changes.cullingFlag });
          }
        }
        break;
      default:
        break;
    }
  });

  unlistenImageEditor = await listen('message-from-image-editor', async (event: any) => {
    const { type, saveAsNew, filePath, sourceFileId, recipeSaved } = event.payload as any;
    const sourceId = Number(sourceFileId || 0);
    if (type === 'success' || type === 'recipe-step') {
      const saveAsContext = sourceId > 0 ? imageEditorSaveAsContexts.get(sourceId) || null : null;
      if (sourceId > 0 && type === 'success') imageEditorSaveAsContexts.delete(sourceId);
      try {
        const editorWindow = await WebviewWindow.getByLabel('imageeditor');
        if (editorWindow && type === 'success') {
          try {
            await editorWindow.destroy();
          } catch (error) {
            console.error('Failed to destroy ImageEditor window from parent:', error);
          }
        }

        if (!saveAsNew && filePath) {
          uiStore.updateFileVersion(filePath);
        }
        if (recipeSaved && sourceId > 0) {
          const refreshed = await refreshEditedFile(sourceId, filePath, true);
          if (refreshed && type === 'success') {
            toast.success(localeMsg.value.tooltip.save_image.success);
          }
        } else {
          await onFileSaved(true, { saveAsNew, filePath, saveAsContext });
        }
      } catch (error) {
        console.error('Failed handling ImageEditor save success:', error);
      }
    } else if (type === 'failed') {
      if (sourceId > 0) imageEditorSaveAsContexts.delete(sourceId);
      await onFileSaved(false);
    }
  });

  // Indexing listeners
  unlistenIndexProgress = await listenIndexProgress(async (event: any) => {
    const { album_id, phase, current, discovered, processed, search_ready, total, search_total, current_size, failed } = event.payload;
    if (libConfig.index.albumQueue.length > 0 && libConfig.index.albumQueue[0] === album_id) {
        noteScanPreview(event.payload);
        libConfig.index.phase = String(phase || libConfig.index.phase || 'discovering');
        libConfig.index.discovered = Number(discovered || 0);
        libConfig.index.processed = Number(processed || current || 0);
        libConfig.index.searchReady = Number(search_ready || 0);
        libConfig.index.indexed = Number(processed || current || 0);
        libConfig.index.total = Number(total || 0);
        libConfig.index.searchTotal = Number(search_total || 0);
        libConfig.index.failed = Number(failed || 0);
        if (
          config.main.sidebarIndex === SIDEBAR.ALBUM &&
          Number(libConfig.album.id || 0) === Number(album_id || 0)
        ) {
          totalFileSize.value = Number(current_size || 0);
        }
        void refreshNativeGridForScan(Number(album_id || 0));
    }
  });

  unlistenIndexFinished = await listenIndexFinished(async (event: any) => {
    const { album_id, phase, indexed, processed, search_ready, total, search_total, failed } = event.payload;
    // notify album list to update cover
    await tauriEmit('album-cover-changed', { albumId: album_id, fileId: null });
    const shouldRefreshCurrentView =
      config.main.sidebarIndex === SIDEBAR.ALBUM &&
      ((Number(libConfig.album.id) > 0 && Number(libConfig.album.id) === Number(album_id))
        // The Folders view lists every album's folders: any finished scan can change it.
        || isFoldersAllLoaded());

    if (libConfig.index.albumQueue.length > 0 && libConfig.index.albumQueue[0] === album_id) {
      libConfig.index.phase = String(phase || 'complete');
      libConfig.index.discovered = Number(total || 0);
      libConfig.index.processed = Number(processed || indexed || 0);
      libConfig.index.searchReady = Number(search_ready || 0);
      libConfig.index.indexed = Number(processed || indexed || 0);
      libConfig.index.total = Number(total || 0);
      libConfig.index.searchTotal = Number(search_total || 0);
      libConfig.index.failed = Number(failed || 0);
      libConfig.index.albumQueue.shift();
      if (libConfig.index.albumQueue.length > 0) {
        processNextAlbum();
      } else {
        syncIndexStatus();
      }
    }

    if (shouldRefreshCurrentView) {
      scanStreamAlbumId.value = null;
      scanStreamPullPending.value = false;
      scanStreamQueuedAlbumId.value = null;
      scanStreamQueuedIndexed.value = 0;
      if (scanStreamFlushTimer) {
        clearTimeout(scanStreamFlushTimer);
        scanStreamFlushTimer = null;
      }
      if (scanVisiblePrefetchTimer) {
        clearTimeout(scanVisiblePrefetchTimer);
        scanVisiblePrefetchTimer = null;
      }
      if (gridViewRef.value) {
        pendingRestoreScrollTop.value = gridViewRef.value.getScrollTop();
      }
      // Avoid duplicated refresh: this explicit refresh replaces the
      // watch(isIndexing) idle refresh for this finish cycle.
      suppressNextIndexingIdleRefresh.value = true;
      selectedItemIndex.value = 0;
      setTimeout(() => {
        updateContent(true);
      }, 200);
    }

    refreshLibraryTotalCount();
  });

  unlistenThumbnailReady = await listen('thumbnail_ready', async (event: any) => {
    const { file_ids, invalidate = true } = event.payload || {};
    if (!Array.isArray(file_ids) || file_ids.length === 0) return;

    const readyIds = new Set(
      file_ids.map((id: any) => Number(id)).filter((id: number) => Number.isFinite(id) && id > 0)
    );
    if (readyIds.size === 0) return;

    // A normal scan emits this event when the thumbnail first becomes ready.
    // The streaming list is already fetching that image, so clearing it here
    // would turn a successful first paint into a second, visible load. Only
    // invalidation events represent an existing thumbnail being replaced.
    if (!invalidate) {
      if (fileList.value.length === 0) return;
      const missingFiles = fileList.value.filter(
        (file: any) => file && !file.isPlaceholder && !file.thumbnail && readyIds.has(Number(file.id || 0))
      );
      if (missingFiles.length > 0) getFileListThumb(missingFiles);
      return;
    }

    // The backend has just replaced these thumbnails after detecting a changed
    // file. Drop their data-URL entries even when this view is empty, so a
    // later list render cannot reuse an outdated image from memory.
    for (const fileId of readyIds) {
      clearCachedThumbnailDataUrl(fileId, config.settings.thumbnailSize);
    }
    if (fileList.value.length === 0) return;

    const loadedFiles = fileList.value.filter(
      (file: any) => file && !file.isPlaceholder && readyIds.has(Number(file.id || 0))
    );
    if (loadedFiles.length === 0) return;

    // Pick up the new modified_at value before rebuilding URLs; it is the
    // persistent cache version for this file's contents.
    await Promise.all(loadedFiles.map(async (file: any) => {
      const refreshed = await getFileInfo(Number(file.id));
      if (refreshed && fileList.value.includes(file)) Object.assign(file, refreshed);
    }));

    // Reload the regenerated thumbnails instead of retaining the old values
    // that arrived with the refreshed file list.
    for (const file of loadedFiles) {
      file.thumbnail = '';
    }

    // Match Refresh file info: changing filePath makes Image.vue reload the
    // currently displayed file after its on-disk contents have changed.
    const activeFile = fileList.value[selectedItemIndex.value];
    if (activeFile && readyIds.has(Number(activeFile.id || 0)) && activeFile.file_path) {
      const activePath = activeFile.file_path;
      activeFile.file_path = '';
      await nextTick();
      activeFile.file_path = activePath;
    }

    getFileListThumb(loadedFiles, 0, 8, true);
  });

  // listen for external refresh requests (e.g. from folder context menu)
  unlistenRefreshContent = await listen('refresh-content', () => {
    // A manual folder refresh must bypass the mtime-sync debounce; otherwise
    // revisiting an already selected folder only reloads stale DB rows.
    lastSyncedAlbumFolder = '';
    updateContent();
  });

  unlistenTriggerPictureHide = await listen('trigger-picture-hide', () => {
    void setFilesHiddenState(true);
  });
  unlistenTriggerPictureUnhide = await listen('trigger-picture-unhide', () => {
    void setFilesHiddenState(false);
  });
  unlistenTriggerAdjustDate = await listen('trigger-adjust-date-time', () => {
    void openAdjustDate();
  });
  unlistenTriggerCreateCollage = await listen('trigger-create-collage', () => {
    void openCollage();
  });
  unlistenTriggerExportToFolder = await listen('trigger-export-to-folder', () => {
    void openExportToFolder();
  });
  unlistenTriggerShortcut = await listen('trigger-shortcut', (event: any) => {
    runMenuShortcut(event.payload?.actionId);
  });
  unlistenTriggerMakePoster = await listen('trigger-make-poster', () => {
    void openPoster();
  });
  unlistenTriggerToggleHiddenPictures = await listen('trigger-toggle-hidden-pictures', async () => {
    await setShowHiddenPictures(Boolean(config.settings.showHiddenPictures));
    clearFolderFileCounts();
    uiStore.clearCountUpdateRequest();
    libConfig.clearLazySidebarCounts();
    void loadFolderSections(true);
    void updateContent(true);
  });

  unlistenTriggerNextAlbum = await listen('trigger-next-album', () => {
    processNextAlbum();
  });

  unlistenFilesDeleted = await listen('files-deleted', async (event: any) => {
    if (event?.payload?.source === 'content') return;
    const deletedIds = Array.isArray(event?.payload?.fileIds)
      ? event.payload.fileIds.map((id: any) => Number(id)).filter((id: number) => id > 0)
      : [];
    const compareFileCount = removeDeletedFilesFromImageViewerSession(deletedIds);
    if (compareFileCount !== undefined) {
      // Re-broadcast with the comparison count after its session snapshot has
      // been updated. The ImageViewer must never fall back to the full list.
      await tauriEmit('files-deleted', {
        source: 'content',
        fileIds: deletedIds,
        fileCount: fileList.value.length,
        compareFileCount,
      });
    }
    if (deletedIds.length === 0 || fileList.value.length === 0) return;

    if (tempViewMode.value !== 'none') {
      updateContent();
      return;
    }

    const deleteSet = new Set(deletedIds);
    let removedAny = false;
    for (let i = fileList.value.length - 1; i >= 0; i--) {
      if (deleteSet.has(fileList.value[i].id)) {
        fileList.value.splice(i, 1);
        removedAny = true;
      }
    }
    if (!removedAny) return;

    totalFileCount.value = fileList.value.length;
    totalFileSize.value = fileList.value.reduce((total, file) => total + file.size, 0);
    if (fileList.value.length === 0) {
      selectedItemIndex.value = -1;
    } else {
      selectedItemIndex.value = Math.min(selectedItemIndex.value, fileList.value.length - 1);
      if (selectedItemIndex.value < 0) selectedItemIndex.value = 0;
    }
    await updateSelectedImage(selectedItemIndex.value);
  });

  unlistenAlbumUpdated = await listen('album-updated', (event: any) => {
    const { albumId, name, filtersChanged } = event.payload || {};
    if (filtersChanged) {
      clearFolderFileCounts();
      uiStore.clearCountUpdateRequest();
      libConfig.clearLazySidebarCounts();
      scheduleContentRefresh(() => refreshContentFromSelectionChange());
    }
    const targetId = Number(albumId || 0);
    if (targetId <= 0 || !name) return;
    for (const file of fileList.value) {
      if (Number(file.album_id) === targetId) {
        file.album_name = name;
      }
    }
  });

  // A queue left "paused" with no album actually paused by the user (e.g. by the
  // old background-setting gate) is stuck; resume it so queued scans can run.
  if (libConfig.index.albumQueue.length > 0 && libConfig.index.status === 2
    && (libConfig.index.pausedAlbumIds as any[]).length === 0 && !showIndexRecoveryMsgbox.value) {
    libConfig.index.status = 1; // the status watcher starts processNextAlbum
  } else if (libConfig.index.albumQueue.length > 0 && libConfig.index.status === 1) {
    processNextAlbum();
  }

  // Face Indexing listeners
  unlistenFaceIndexProgress = await listenFaceIndexProgress((event: any) => {
    if (config.main.sidebarIndex === SIDEBAR.PERSON && fileList.value.length > 0) {
      clearContentRows();
      totalFileCount.value = 0;
      totalFileSize.value = 0;
      scrollPosition.value = 0;
      selectedItemIndex.value = -1;
    }
  });
});

function restoreInitialSelectionIfNeeded() {
  if (hasRestoredInitialSelection || pendingInitialSelectedIndex < 0 || fileList.value.length === 0) {
    return;
  }

  selectedItemIndex.value = Math.min(pendingInitialSelectedIndex, fileList.value.length - 1);
  hasRestoredInitialSelection = true;
  void updateSelectedImage(selectedItemIndex.value);
}

onBeforeUnmount(() => {
  if (scanStreamFlushTimer) {
    clearTimeout(scanStreamFlushTimer);
    scanStreamFlushTimer = null;
  }
  if (scanVisiblePrefetchTimer) {
    clearTimeout(scanVisiblePrefetchTimer);
    scanVisiblePrefetchTimer = null;
  }
  if (layoutRefreshTimer) {
    clearTimeout(layoutRefreshTimer);
    layoutRefreshTimer = null;
  }
  ++visibleRangeSeqId;
  for (const cancel of [...albumPreloadCancels]) cancel();
  albumPreloadedImages.clear();
  window.removeEventListener('keydown', handleLocalKeyDown);
  window.removeEventListener(PREVIEW_WINDOW_FOCUS_RESTORED, restoreOpenPreviewFocus);
  window.removeEventListener('keyup', handleLocalKeyUp);
  // unlisten
  unlistenImageViewer();
  if (unlistenImageEditor) unlistenImageEditor();
  if (unlistenKeydown) unlistenKeydown();
  if (unlistenExternalSearch) unlistenExternalSearch();
  if (unlistenTriggerNextAlbum) unlistenTriggerNextAlbum();
  if (unlistenIndexProgress) unlistenIndexProgress();
  if (unlistenIndexFinished) unlistenIndexFinished();
  if (unlistenThumbnailReady) unlistenThumbnailReady();
  if (unlistenRefreshContent) unlistenRefreshContent();
  if (unlistenTriggerPictureHide) unlistenTriggerPictureHide();
  if (unlistenTriggerPictureUnhide) unlistenTriggerPictureUnhide();
  if (unlistenTriggerAdjustDate) unlistenTriggerAdjustDate();
  if (unlistenTriggerCreateCollage) unlistenTriggerCreateCollage();
  if (unlistenTriggerExportToFolder) unlistenTriggerExportToFolder();
  if (unlistenTriggerShortcut) unlistenTriggerShortcut();
  if (unlistenTriggerMakePoster) unlistenTriggerMakePoster();
  if (unlistenTriggerToggleHiddenPictures) unlistenTriggerToggleHiddenPictures();
  if (unlistenFilesDeleted) unlistenFilesDeleted();
  if (unlistenAlbumUpdated) unlistenAlbumUpdated();
  if (unlistenFaceIndexProgress) unlistenFaceIndexProgress();
  if (unlistenPasteClipboard) unlistenPasteClipboard();
  if (domDragEnter) document.removeEventListener('dragenter', domDragEnter);
  if (domDragLeave) document.removeEventListener('dragleave', domDragLeave);
  if (domDragOver) document.removeEventListener('dragover', domDragOver);
  if (domDragEnd) document.removeEventListener('dragend', domDragEnd);
  if (domDrop) document.removeEventListener('drop', domDrop);
  removeDragGhost();
});

/// watch appearance
watch(() => config.settings.appearance, (newAppearance) => {
  setTheme(newAppearance, newAppearance === 0 ? config.settings.lightTheme : config.settings.darkTheme);
});

/// watch light theme
watch(() => config.settings.lightTheme, (newLightTheme) => {
  setTheme(config.settings.appearance, newLightTheme);
});

/// watch dark theme
watch(() => config.settings.darkTheme, (newDarkTheme) => {
  setTheme(config.settings.appearance, newDarkTheme);
});

/// watch language
watch(() => config.settings.language, (newLanguage) => {
    locale.value = newLanguage; // update locale based on config.settings.language
    updateContent();
});

// Load tags when info panel is opened
watch(() => isInfoPanelOpen.value, async (newShow) => {
  const index = selectedItemIndex.value;
  if (newShow && index >= 0 && index < fileList.value.length) {
    const file = fileList.value[index];
    if (isRealFileItem(file) && file.has_tags && !file.tags) {
      // Load tags if has_tags is true but tags not yet loaded
      const tags = await getTagsForFile(file.id);
      if (fileList.value[index] === file) {
        file.tags = tags;
      }
    }
  }
});

watch(() => libConfig.index.status, (newStatus) => {
  if (newStatus === 1 && libConfig.index.albumQueue.length > 0 && !isRecoveryInProgress.value) {
    processNextAlbum();
  }
});

watch(() => libConfig.index.albumQueue.length, (newLength) => {
   if (newLength > 0 && libConfig.index.status === 0) {
       libConfig.index.status = 1; 
   }
});

// Queued album scans are explicit user requests and run regardless of the
// background setting, so turning it off no longer pauses the queue.
watch(() => config.settings.processLibraryInBackground, (enabled) => {
  if (enabled && libConfig.index.albumQueue.length > 0) {
    libConfig.index.status = 1;
  }
});

watch(
  () => [config.settings.showSubfolderFiles, libConfig._libraryId],
  () => {
    clearFolderFileCounts();
  },
);

watch(() => libConfig._libraryId, () => {
  uiStore.clearCountUpdateRequest();
});


/// watch for file list changes
watch(
  () => JSON.stringify({
    sidebar: config.main.sidebarIndex,
    pane: libConfig.activePane,
    collectionId: libConfig.collection.selectedId,
    libraryItem: libConfig.library.item,
    smartId: libConfig.library.smartId,
    album: [libConfig.album.id, libConfig.album.folderId, libConfig.album.folderPath, libConfig.album.selected],
    smartAlbum: [libConfig.smartAlbum.type, libConfig.smartAlbum.id],
    personId: libConfig.person.id,
    calendar: [config.calendar.view, libConfig.calendar.year, libConfig.calendar.quarter, libConfig.calendar.month, libConfig.calendar.date],
    tagId: libConfig.tag.id,
    tagGroupId: libConfig.tag.groupId,
    location: [libConfig.location.admin1, libConfig.location.name],
    camera: [config.camera.isCamera, libConfig.camera.make, libConfig.camera.model, (libConfig.camera as any).lensMake, (libConfig.camera as any).lensModel],
  }),
  (nextView, previousView) => {
    if (previousView !== undefined && nextView !== previousView) {
      const next = JSON.parse(nextView);
      const previous = JSON.parse(previousView);
      if (isContinuousLibraryQuery() && next.pane === 'main' && previous.pane === 'main'
          && [SIDEBAR.PERSON, SIDEBAR.ALBUM].includes(previous.sidebar)
          && (isPeopleViewMove(next.personId) || isFolderViewMove())) {
        next.sidebar = previous.sidebar;
        next.personId = previous.personId;
        next.album = previous.album;
        if (JSON.stringify(next) === JSON.stringify(previous)) return;
      }
      if (next.personId !== previous.personId && isPeopleViewMove(next.personId)) {
        next.personId = previous.personId;
        if (JSON.stringify(next) === JSON.stringify(previous)) return;
      }
      if (JSON.stringify(next.album) !== JSON.stringify(previous.album) && isFolderViewMove()) {
        next.album = previous.album;
        if (JSON.stringify(next) === JSON.stringify(previous)) return;
      }
      pendingFocusedFileId = null;
      if (selectMode.value) selectNoneInCurrentList();
    }
  },
);

watch(
  () => [
    config.main.sidebarIndex,      // toolbar index
    libConfig.activePane,          // main content or collection tray
    libConfig.collection.selectedId, // collection
    (libConfig.library as any).item, // library
    libConfig.library.smartId,
    libConfig.album.id, libConfig.album.folderId, libConfig.album.folderPath, libConfig.album.selected, // album
    libConfig.smartAlbum.type, libConfig.smartAlbum.id,
    // Count and cover updates are query outputs, not refresh triggers.
    JSON.stringify((libConfig.smartAlbums || []).map(({ count, coverFileId, ...rest }: any) => rest)), // smart album
    libConfig.search.searchText,
    JSON.stringify(libConfig.search.searchTokens),
    libConfig.rating.item, // rating
    libConfig.culling.item, // culling
    config.search.fileType, config.search.sortType, config.search.sortOrder, // search and sort 
    config.settings.showSubfolderFiles,                                            // album folder view
    config.settings.folderSort, config.settings.calendarSort, config.settings.categorySort, config.search.groupBy, // group sorting and filtering
    libConfig.person.id,                                                              // person
    config.calendar.view, libConfig.calendar.year, libConfig.calendar.quarter, libConfig.calendar.month, libConfig.calendar.date, // calendar
    libConfig.tag.id, libConfig.tag.groupId, libConfig.tag.activateTick, // tag
    libConfig.location.admin1, libConfig.location.name,                               // location
    libConfig.camera.make, libConfig.camera.model,                                    // camera 
    config.camera.isCamera, (libConfig.camera as any).lensMake, (libConfig.camera as any).lensModel, // lens
    config.settings.face?.minimumUnnamedSightings, config.leftStack.unnamedCollapsed,
    config.settings.face?.hideDuplicateUnnamed,
    plainSearchSubmission.value,
  ], 
  (values, previousValues) => {
    // Replacing smartAlbums creates a new outer array even if these values match.
    if (previousValues && values.every((value, index) => value === previousValues[index])) return;
    // People view: a sidebar click scrolls to that person's section, and scrolling
    // moves the sidebar; neither reloads.
    const changedSlots = previousValues
      ? values.map((value, index) => (value !== previousValues[index] ? index : -1)).filter(index => index >= 0)
      : [];
    // Crossing the People/Folder boundary (or clicking either sidebar) keeps the
    // same row list and geometry. Scroll-originated changes only move the highlight.
    if (isContinuousLibraryQuery() && tempViewMode.value === 'none'
        && values[1] === 'main' && previousValues?.[1] === 'main'
        && [SIDEBAR.PERSON, SIDEBAR.ALBUM].includes(previousValues[0] as any)
        && changedSlots.every(index => [0, 5, 6, 7, 8, 24].includes(index))) {
      if (isPeopleViewMove(libConfig.person.id)) {
        const personId = Number(libConfig.person.id);
        if (peopleScrollSyncId !== personId) void scrollToPersonSection(personId);
        peopleScrollSyncId = 0;
        contentTitle.value = localeMsg.value.sidebar.people;
        return;
      }
      if (isFolderViewMove()) {
        const target = loadedFolderViewTarget() || String(groupedTimelineGroups.value.find((g: any) => !Number(g.groupId))?.groupId || '');
        if (folderScrollSyncPath !== target && !(changedSlots.length === 1 && changedSlots[0] === 6)) {
          if (target) void scrollToFolderSection(target);
        }
        folderScrollSyncPath = '';
        contentTitle.value = localeMsg.value.sidebar?.album || 'Folders';
        return;
      }
    }
    if (
      changedSlots.length === 1
      && values[changedSlots[0]] === libConfig.person.id
      && isPeopleViewMove(libConfig.person.id)
    ) {
      const personId = Number(libConfig.person.id);
      if (peopleScrollSyncId !== personId) void scrollToPersonSection(personId);
      peopleScrollSyncId = 0;
      return;
    }
    // Folders view: only the album selection (slots 5-8) changed and it points at a
    // loaded section - scroll there instead of reloading.
    if (
      changedSlots.length > 0
      && changedSlots.every(index => index >= 5 && index <= 8)
      && isFolderViewMove()
    ) {
      const target = loadedFolderViewTarget() || '';
      const fromScroll = folderScrollSyncPath !== '' && folderScrollSyncPath === target;
      folderScrollSyncPath = '';
      // A folder id resolved after the click: same folder, already there.
      const idOnly = changedSlots.length === 1 && changedSlots[0] === 6;
      if (!fromScroll && !idOnly) {
        if (target) void scrollToFolderSection(target);
        else gridViewRef.value?.scrollToRowIndex(0);
      }
      return;
    }
    contentQueryRefreshPending = true;
    // Clear active adjustments when the file list changes to avoid unnecessary confirmation dialogs
    uiStore.clearActiveAdjustments();

    // Entering the temporary person result updates person.id so face overlays
    // can identify the matched person. Ignore only that internal sync; later
    // query-context changes exit this temporary view like similar-image search.
    if (tempViewMode.value === 'person' && suppressPersonContextRefresh) {
      contentQueryRefreshPending = false;
      return;
    }

    // A changed query context invalidates other temporary result lists. Return
    // to the normal view instead of refreshing or retaining the temporary list.
    if (tempViewMode.value !== 'none') {
      updateContent();
      return;
    }
    
    scheduleContentRefresh(() => {
      // Double check in case tempViewMode changed during setTimeout
      if (tempViewMode.value !== 'none') {
        contentQueryRefreshPending = false;
        return;
      }

      refreshContentFromSelectionChange();
    });
  }, 
  { immediate: true }
);

watch(
  () => uiStore.countUpdateTick,
  async () => {
    const request = uiStore.countUpdateRequest;
    if (
      !request
      || contentQueryRefreshPending
      || !contentReady.value
      || !contentCountIsAuthoritative.value
      || tempViewMode.value !== 'none'
    ) return;

    const requestId = ++sidebarCountRequestId;
    try {
      const result = await getCurrentQueryCountAndSum();
      if (requestId !== sidebarCountRequestId || uiStore.countUpdateRequest !== request) return;
      if (result) {
        commitRequestedSidebarCount(Number(result[0] || 0), request);
      } else {
        uiStore.clearCountUpdateRequest();
      }
    } catch (error) {
      console.error('Failed to refresh sidebar count:', error);
      if (requestId === sidebarCountRequestId && uiStore.countUpdateRequest === request) {
        uiStore.clearCountUpdateRequest();
      }
    }
  },
);

watch(
  () => Number(libConfig.album.activateTick || 0),
  () => {
    if (!showQuickView.value) return;
    showQuickView.value = false;
    stopSlideShow();
  }
);

// watch for selected item (not in select mode)
// Set while applying an index change that originated from the image viewer, so
// the push below does not echo the same index back to the viewer.
let suppressImageViewerSync = false;
watch(() => selectedItemIndex.value, (newIndex, oldIndex) => {
  if(oldIndex >= 0 && oldIndex !== newIndex && fileList.value[oldIndex]?.rotate >= 360) {
    fileList.value[oldIndex].rotate %= 360;
  }
  void setLastSelectedItemIndex(Number(newIndex ?? -1));
  // A photo the list has not fetched yet (keyboard moved past the loaded rows): fetch it now.
  if (newIndex >= 0 && fileList.value[newIndex] && !isRealFileItem(fileList.value[newIndex])) {
    void fetchDataRange(newIndex, Math.min(fileList.value.length, newIndex + 40));
  }
  updateSelectedImage(newIndex);
  if (!nativeGridOn.value) void nextTick().then(rememberWebFolderPosition);
  // Keep an open image viewer in sync with the main-window selection.
  if (!suppressImageViewerSync) {
    void syncSelectionToImageViewer(newIndex);
  }
});

// watch for show preview or layout change
watch(() => config.settings.grid.style, () => {
  updateSelectedImage(selectedItemIndex.value);
  stopSlideShow();
});

watch(
  () => Boolean(isFilmstripView.value),
  (isFilmstrip) => {
    if (!isFilmstrip) stopSlideShow();
    if (isPersonView.value) {
      const file = fileList.value[selectedItemIndex.value];
      const state = personFaces.people.get(Number(libConfig.person.id));
      pendingFocusedFileId = state && (state.confirmedFaces.has(Number(file?.id))
        || state.suggestions.has(Number(file?.id)) || state.ignored.has(Number(file?.id))) ? Number(file.id) : null;
      selectedItemIndex.value = 0;
      if (tempViewMode.value === 'person') void enterPersonTempView(Number(libConfig.person.id), libConfig.person.name || '');
      else void updateContent(true, false);
      return;
    }
    resetGroupingState();
    void nextTick(() => gridViewRef.value?.refreshLayout?.());
  },
);

function disablePreviewModes() {
  showQuickView.value = false;
  stopSlideShow();
}

// Store a column count once, migrated from the old size slider at the first measured width. A
// saved count is only ever changed by the user: the width at startup (before the window's saved
// size is restored) clamps what is shown, and must not overwrite the owner's zoom level.
watch(() => [containerWidth.value, isPersonFaceView.value, usesColumnGrid.value, config.settings.thumbnailSize], () => {
  if (!usesColumnGrid.value || containerWidth.value <= 0) return;
  if (!savedGridColumns()) activeGridColumns.value = activeGridColumns.value;
}, { immediate: true });

watch(gridSize, (newSize, oldSize) => {
  if (newSize === oldSize) return;
  if (showQuickView.value || isSlideShow.value) {
    disablePreviewModes();
  }
});

function toggleFilmstripView() {
  showQuickView.value = false;
  // Filmstrip is a select-only view: clicking it when already active is a no-op.
  if (isFilmstripView.value) return;
  config.settings.grid.viewMode = 'filmstrip';
  filmStripZoomFit.value = true;
}

function toggleMapView() {
  if (showQuickView.value) {
    closeQuickPreview();
    return;
  }
  if (tempViewMode.value === 'map') {
    exitTempViewMode();
    return;
  }
  // Map is a select-only view: clicking it when already active is a no-op.
  if (isMapView.value) return;
  if (selectMode.value) handleSelectMode(false);
  config.settings.grid.viewMode = 'map';
}

function openMapClusterTempView(payload: { fileIds?: number[]; minLat: number; maxLat: number; minLon: number; maxLon: number; count: number; view: { lat: number; lon: number; zoom: number } }) {
  if (tempViewMode.value === 'none') backupState.value = createViewBackup();
  mapTempViewState.value = payload.view;
  currentThumbRequestId++;
  tempViewMode.value = 'map';
  showQuickView.value = false;
  contentTitle.value = t('map.photos_in_view', { count: payload.count });
  const requestId = ++currentContentRequestId;
  showLoadingContent(requestId);
  scrollPosition.value = 0;
  selectedItemIndex.value = 0;
  const gpsParams = {
    ...currentQueryParams.value,
    gpsMinLat: payload.minLat,
    gpsMaxLat: payload.maxLat,
    gpsMinLon: payload.minLon,
    gpsMaxLon: payload.maxLon,
  };

  if (payload.fileIds) {
    void getMapSearchClusterFileList(payload.fileIds, gpsParams, requestId, true);
    return;
  }

  if (currentQuerySource.value === 'search') {
    void getMapSearchClusterFileList(currentSearchFileIds.value, gpsParams, requestId);
    return;
  }

  if (currentQuerySource.value === 'smart' && currentSmartQueryParams.value) {
    void getFileList(gpsParams, requestId, {
      source: 'smart',
      smartParams: {
        ...currentSmartQueryParams.value,
        gpsMinLat: payload.minLat,
        gpsMaxLat: payload.maxLat,
        gpsMinLon: payload.minLon,
        gpsMaxLon: payload.maxLon,
      },
    });
    return;
  }

  void getFileList(gpsParams, requestId, currentQuerySource.value === 'collection'
    ? { source: 'collection', collectionId: currentCollectionId.value }
    : null);
}

let mapPreviewRequestId = 0;
let mapSelectionRequestId = 0;
async function selectMapFile(fileId: number) {
  const requestId = ++mapSelectionRequestId;
  const index = await resolveFileIndexForDedup(fileId);
  if (requestId !== mapSelectionRequestId || index < 0) return;
  handleItemClicked(index);
}

async function openMapPreviewFile(fileId: number) {
  const requestId = ++mapPreviewRequestId;
  const index = await resolveFileIndexForDedup(fileId);
  if (requestId !== mapPreviewRequestId || index < 0) return;
  handleItemDblClicked(index);
}

function cycleGridStyle() {
  showQuickView.value = false;
  // When grid layout isn't the active view (map or filmstrip), just switch to
  // grid layout; only cycle the style when grid layout is already active.
  if (config.settings.grid.viewMode !== 'grid') {
    config.settings.grid.viewMode = 'grid';
    return;
  }
  // Cycle between card, tile, justified, and masonry.
  config.settings.grid.style = (config.settings.grid.style + 1) % 4;
  void tauriEmit('settings-gridStyle-changed', config.settings.grid.style);
}

// Track pending requests to avoid duplicates
const pendingRequests = new Set();

const getCurrentQueryCountAndSum = () => {
  if (currentQuerySource.value === 'search') {
    return Promise.resolve([
      currentSearchFileIds.value.length,
      fileList.value.reduce((total, file) => total + Number(file?.size || 0), 0),
    ]);
  }
  if (currentQuerySource.value === 'collection' && currentCollectionId.value) {
    return getCollectionCountAndSum(currentCollectionId.value, currentQueryParams.value);
  }
  if (currentQuerySource.value === 'smart' && currentSmartQueryParams.value) {
    return getSmartQueryCountAndSum(currentSmartQueryParams.value);
  }
  return getQueryCountAndSum(currentQueryParams.value);
};

const getCurrentQueryTimeLine = () => {
  if (currentQuerySource.value === 'collection' || currentQuerySource.value === 'search') {
    return Promise.resolve([]);
  }
  if (currentQuerySource.value === 'smart' && currentSmartQueryParams.value) {
    return getSmartQueryTimeLine(currentSmartQueryParams.value);
  }
  return getQueryTimeLine(currentQueryParams.value);
};

const getCurrentQueryFiles = async (offset: number, limit: number) => {
  if (currentQuerySource.value === 'search') {
    const requestId = currentContentRequestId;
    const rows = fileList.value.slice(offset, offset + limit);
    const ids = rows.filter(isPendingFileItem).map(file => Number(file.id));
    if (!ids.length) return rows;
    const loaded = new Map(((await getFilesByIds(ids)) || []).map((file: any) => [Number(file.id), file]));
    if (requestId !== currentContentRequestId) return [];
    return rows.map(file => loaded.get(Number(file.id)) || file);
  }
  if (currentQuerySource.value === 'collection' && currentCollectionId.value) {
    return getCollectionFiles(currentCollectionId.value, currentQueryParams.value, offset, limit);
  }
  if (currentQuerySource.value === 'smart' && currentSmartQueryParams.value) {
    return getSmartQueryFiles(currentSmartQueryParams.value, offset, limit);
  }
  return getQueryFiles(currentQueryParams.value, offset, limit);
};

const getCurrentGroupedQueryRows = async (offset: number, limit: number) => {
  if (currentQuerySource.value === 'search') {
    const requestId = currentContentRequestId;
    const rows = groupedRows.value.slice(offset, offset + limit);
    const ids = rows.filter(row => isItemRow(row) && row.isPlaceholder).map(row => Number(row.file.id));
    if (!ids.length) return { rows };
    const loaded = new Map(((await getFilesByIds(ids)) || []).map((file: any) => [Number(file.id), file]));
    if (requestId !== currentContentRequestId) return { rows: [] };
    await prepareSearchThumbnails([...loaded.values()], ids.length, config.settings.thumbnailSize);
    return { rows: rows.map(row => {
      const file = isItemRow(row) ? loaded.get(Number(row.file?.id)) : null;
      return file ? { ...row, file: { ...file, search_match_label: row.file.search_match_label, search_match_section: row.file.search_match_section }, isPlaceholder: false } : row;
    }) };
  }
  if (currentQuerySource.value === 'collection' && currentCollectionId.value) {
    return getCollectionGroupedQueryRows(currentCollectionId.value, getGroupingQueryParams(), offset, limit);
  }
  if (currentQuerySource.value === 'smart' && currentSmartQueryParams.value) {
    return getSmartGroupedQueryRows(getGroupingQueryParams(), offset, limit);
  }
  return getGroupedQueryRows(getGroupingQueryParams(), offset, limit);
};

const getCurrentQueryFileIds = () => {
  if (currentQuerySource.value === 'search') {
    return Promise.resolve([...currentSearchFileIds.value]);
  }
  if (currentQuerySource.value === 'collection' && currentCollectionId.value) {
    return getCollectionQueryFileIds(currentCollectionId.value, getGroupingQueryParams());
  }
  if (currentQuerySource.value === 'smart' && currentSmartQueryParams.value) {
    return getSmartQueryFileIds(getGroupingQueryParams());
  }
  return getQueryFileIds(getGroupingQueryParams());
};

async function refreshDedupSmartFileIds(requestId: number, params: any) {
  try {
    const fileIds = await getSmartQueryFileIds(params);
    if (requestId !== currentContentRequestId || currentQuerySource.value !== 'smart') return;
    dedupSmartFileIds.value = (Array.isArray(fileIds) ? fileIds : [])
      .map((id: any) => Number(id))
      .filter((id: number) => Number.isFinite(id) && id > 0);
  } catch (error) {
    console.error('refreshDedupSmartFileIds error:', error);
    if (requestId === currentContentRequestId && currentQuerySource.value === 'smart') {
      dedupSmartFileIds.value = [];
    }
  }
}

const getCurrentQueryFilePosition = async (fileId: number) => {
  if (currentQuerySource.value === 'search') {
    return currentSearchFileIds.value.findIndex(id => Number(id) === Number(fileId));
  }
  if (currentQuerySource.value === 'collection' && currentCollectionId.value) {
    const ids = await getCollectionQueryFileIds(currentCollectionId.value, currentQueryParams.value);
    return Array.isArray(ids) ? ids.findIndex((id: number) => Number(id) === Number(fileId)) : null;
  }
  if (currentQuerySource.value === 'smart' && currentSmartQueryParams.value) {
    return getSmartQueryFilePosition(currentSmartQueryParams.value, fileId);
  }
  return getQueryFilePosition(currentQueryParams.value, fileId);
};

async function fetchDataRange(start: number, end: number, reverse = false) {
  if (groupedModeActive.value) {
    return fetchGroupedRowsRange(start, end, reverse);
  }

  const requestId = currentContentRequestId;

  // Clamp range
  start = Math.max(0, start);
  end = Math.min(totalFileCount.value, end);
  
  if (start >= end || requestId !== currentContentRequestId) return;

  // Fetch in chunks
  // Keep normal browsing requests close to the actual viewport size. Large
  // fixed chunks make the initial "all files" view decode metadata and fetch
  // thumbnails for many items that are not yet visible.
  const chunkSize = Math.max(
    1,
    Math.min(selectionChunkSize.value, Math.max(32, visibleItemCount.value)),
  );
  const startChunk = Math.floor(start / chunkSize);
  const endChunk = Math.floor((end - 1) / chunkSize);
  const chunkPromises: Promise<void>[] = [];

  const chunkStartIdx = reverse ? endChunk : startChunk;
  const chunkEndIdx = reverse ? startChunk : endChunk;
  for (let i = chunkStartIdx; reverse ? i >= chunkEndIdx : i <= chunkEndIdx; reverse ? i-- : i++) {
    const chunkStart = i * chunkSize;
    const chunkEnd = Math.min(totalFileCount.value, chunkStart + chunkSize);
    
    // Check if this chunk still contains any placeholders.
    let chunkNeedsLoad = false;
    for (let idx = chunkStart; idx < chunkEnd; idx++) {
      if (isPendingFileItem(fileList.value[idx])) {
        chunkNeedsLoad = true;
        break;
      }
    }

    if (chunkNeedsLoad) {
      const key = `${requestId}:${chunkStart}-${chunkSize}`;
      if (pendingRequests.has(key)) {
        continue;
      }
      
      pendingRequests.add(key);
      
      const promise = getCurrentQueryFiles(chunkStart, chunkSize)
        .then(async (newFiles) => {
          if (requestId !== currentContentRequestId) return;
          if (newFiles) {
            // Update fileList and collect reactive references
            const filesToFetch = [];
            for (let j = 0; j < newFiles.length; j++) {
              if (requestId !== currentContentRequestId) return;
              if (chunkStart + j >= fileList.value.length) continue;

              const existingItem = fileList.value[chunkStart + j];
              // Avoid replacing already-loaded items; this prevents thumbnail flicker.
              if (existingItem && !existingItem.isPlaceholder) {
                continue;
              }

              // Preserve client-side state when upgrading placeholder -> real item.
              const fileId = Number(newFiles[j]?.id || 0);
              const isSelected = Boolean(existingItem?.isSelected) || (fileId > 0 && selectedFileIds.has(fileId));
              const rotate = existingItem ? (existingItem.rotate || 0) : 0;
              const thumbnail = existingItem?.thumbnail;

              fileList.value[chunkStart + j] = {
                ...newFiles[j],
                isSelected,
                rotate: rotate || newFiles[j].rotate || 0,
                thumbnail,
              };
              if (isSelected && fileId > 0 && !selectedFileIds.has(fileId)) {
                selectedFileIds.add(fileId);
                applySelectionDelta(fileList.value[chunkStart + j], 1);
              }

              // In scan streaming mode, total size starts at 0 and should grow
              // as placeholders are upgraded to real files.
              if (isScanStreamingMode.value) {
                totalFileSize.value += Number(newFiles[j]?.size || 0);
              }
              filesToFetch.push(fileList.value[chunkStart + j]);

              // Update ImageViewer if the selected file is loaded
              if (chunkStart + j === selectedItemIndex.value) {
                if (selectedItemIndex.value === 0) {
                  openImageViewer(selectedItemIndex.value, false, true);
                } else {
                  openImageViewer(selectedItemIndex.value, false);
                }
                updateSelectedImage(selectedItemIndex.value);
              }
            }
            // Trigger layout update as soon as metadata is available
            scheduleLayoutRefresh();
            // Fetch thumbnails for these files; await so the phase completes only when images are ready
            if (filesToFetch.length > 0) {
              if (reverse) filesToFetch.reverse();
              await getFileListThumb(filesToFetch);
            }
          }
        })
        .catch(err => {
            console.error(`Error fetching chunk ${key}:`, err);
        })
        .finally(() => {
          pendingRequests.delete(key);
        });

      chunkPromises.push(promise);
    } else {
        // console.log(`Chunk already loaded or invalid: ${chunkStart}`);
    }
  }

  if (chunkPromises.length > 0) {
    await Promise.all(chunkPromises);
  }
}

function peopleViewportChunks(start: number, end: number, size: number) {
  const ranges: { start: number; end: number }[] = [];
  for (const group of groupedTimelineGroups.value) {
    const sectionStart = Number(group.rowIndex) + 1;
    const sectionEnd = sectionStart + Number(group.count);
    const first = Math.max(start, sectionStart);
    const last = Math.min(end, sectionEnd);
    if (first >= last) continue;
    for (let row = sectionStart + Math.floor((first - sectionStart) / size) * size; row < last; row += size) {
      ranges.push({ start: row, end: Math.min(sectionEnd, row + size) });
    }
  }
  return ranges;
}

async function fetchGroupedRowsRange(start: number, end: number, reverse = false) {
  const requestId = currentContentRequestId;

  start = Math.max(0, start);
  end = Math.min(totalRowCount.value, end);
  if (start >= end || requestId !== currentContentRequestId) return;

  const peopleView = isPeopleAllQuery() || isAlbumThumbnailView.value;
  // One screen per request in every grouped view (Build 42): Calendar and the other date-sectioned
  // views asked for 500 rows a chunk and waited for all of them.
  const chunkSize = Math.max(1, Math.min(selectionChunkSize.value, Math.max(32, visibleItemCount.value)));
  const startChunk = Math.floor(start / chunkSize);
  const endChunk = Math.floor((end - 1) / chunkSize);
  const chunkPromises: Promise<void>[] = [];

  const ranges = peopleView ? peopleViewportChunks(start, end, chunkSize)
    : Array.from({ length: endChunk - startChunk + 1 }, (_, i) => ({
      start: (startChunk + i) * chunkSize,
      end: Math.min(totalRowCount.value, (startChunk + i + 1) * chunkSize),
    }));
  // A folder jump needs one screen of metadata, not separate responses that each
  // mount part of the screen and repeat the complete section list over IPC. The same holds for
  // a Timeline jump in Calendar and the other date-sectioned views (Build 42): one request, one
  // render of the new screen. People keeps its viewport-first chunks.
  if (ranges.length > 1 && (isAlbumThumbnailView.value || !peopleView)) {
    ranges.splice(0, ranges.length, { start: ranges[0].start, end: ranges[ranges.length - 1].end });
  }
  if (reverse) ranges.reverse();
  for (const range of ranges) {
    const chunkStart = range.start;
    const chunkEnd = range.end;
    let chunkNeedsLoad = false;
    for (let idx = chunkStart; idx < chunkEnd; idx++) {
      if (isPendingFileItem(groupedRows.value[idx])) {
        chunkNeedsLoad = true;
        break;
      }
    }
    if (!chunkNeedsLoad) continue;

    const key = `${requestId}:grouped:${chunkStart}-${chunkEnd}`;
    if (pendingRequests.has(key)) continue;
    pendingRequests.add(key);

    const promise = getCurrentGroupedQueryRows(chunkStart, chunkEnd - chunkStart)
      .then(async (result) => {
        if (requestId !== currentContentRequestId) return;
        const normalized = normalizeGroupedRowsResult(result);
        const filesToFetch = applyGroupedRows(normalized.rows, chunkStart);

        scheduleLayoutRefresh();
        if (filesToFetch.length > 0) {
          if (reverse) filesToFetch.reverse();
          await getFileListThumb(filesToFetch);
        }
      })
      .catch(err => {
        console.error(`Error fetching grouped chunk ${key}:`, err);
      })
      .finally(() => {
        pendingRequests.delete(key);
      });

    chunkPromises.push(promise);
  }

  if (chunkPromises.length > 0) {
    await Promise.all(chunkPromises);
  }
}

function normalizeGridRow(row: any, rowIndex: number) {
  if (!row) {
    return {
      id: `grouped-missing-${rowIndex}`,
      isPlaceholder: true,
    };
  }
  if (row?.type === 'group') {
    const groupId = String(row.group_id ?? row.groupId ?? row.id ?? `group-${rowIndex}`);
    return {
      ...row,
      type: 'group',
      id: row.row_id ?? row.rowId ?? `group-row-${groupId}`,
      group_id: groupId,
      label: formatGroupLabel(row.label ?? ''),
      count: Number(row.count || 0),
      ...sectionHeaderFields(groupId),
    };
  }

  const file = row?.file ?? row;
  const fileIndex = Number(row?.file_index ?? row?.fileIndex ?? rowIndex);
  const groupId = row?.group_id ?? row?.groupId;
  return {
    ...row,
    type: 'item',
    id: row?.row_id ?? row?.rowId ?? `item-row-${file?.id ?? rowIndex}`,
    group_id: groupId ? String(groupId) : '',
    file_index: fileIndex,
    file,
  };
}

const preservedThumbByFileId = new Map<number, string>();

function applyGroupedRows(rows: any[], rowOffset: number) {
  const filesToFetch: any[] = [];
  for (let j = 0; j < rows.length; j++) {
    const rowIndex = rowOffset + j;
    if (rowIndex >= groupedRows.value.length) continue;
    const row = normalizeGridRow(rows[j], rowIndex);

    if (isGroupRow(row)) {
      groupedRows.value[rowIndex] = row;
      const groupId = String(row.group_id || '');
      if (groupId) {
        groupMetaMap.set(groupId, {
          count: Number(row.count || 0),
          size: Number(row.size || 0),
        });
        if (groupSelectedCountMap.value[groupId] === undefined) {
          updateGroupSelectedCount(groupId, 0);
        }
        if (groupSelectedSizeMap.value[groupId] === undefined) {
          updateGroupSelectedSize(groupId, 0);
        }
      }
      continue;
    }

    if (isItemRow(row)) {
      const fileIndex = Number(row.file_index);
      const file = row.file;
      if (!Number.isFinite(fileIndex) || fileIndex < 0 || fileIndex >= fileList.value.length || !file) {
        groupedRows.value[rowIndex] = row;
        continue;
      }

      const existingItem = fileList.value[fileIndex];
      const fileId = Number(file?.id || 0);
      const isSelected = Boolean(existingItem?.isSelected) || (fileId > 0 && selectedFileIds.has(fileId));
      const rotate = existingItem ? (existingItem.rotate || 0) : 0;
      const thumbnail = (Number(existingItem?.id) === fileId && existingItem?.thumbnail)
        ? existingItem.thumbnail
        : (fileId > 0 ? preservedThumbByFileId.get(fileId) : undefined);
      const nextFile = {
        ...file,
        ...peopleSectionFields(row),
        isSelected,
        rotate: rotate || file.rotate || 0,
        thumbnail,
      };
      fileList.value[fileIndex] = nextFile;
      if (isPeopleAllQuery()) notePeopleFileIndex(fileId, fileIndex);
      row.file = fileList.value[fileIndex];
      groupedRows.value[rowIndex] = row;
      if (isSelected && fileId > 0 && !selectedFileIds.has(fileId)) {
        selectedFileIds.add(fileId);
        applySelectionDelta(fileList.value[fileIndex], 1);
      }

      const groupId = String(row.group_id || '');
      if (groupId && fileId) fileIdToGroupId.set(fileId, groupId);
      if (!fileList.value[fileIndex].thumbnail) {
        filesToFetch.push(fileList.value[fileIndex]);
      }

      if (fileIndex === selectedItemIndex.value) {
        openImageViewer(selectedItemIndex.value, false, selectedItemIndex.value === 0);
        updateSelectedImage(selectedItemIndex.value);
      }
    }
  }
  return filesToFetch;
}

// LAP-064: a scan adds files the native grid has not read; re-read its rows about once a second
// so photos appear as they are found, and bring the scanned folder into view once, when it is
// the folder open (later refreshes leave the view where the user put it).
let nativeScanRefreshAt = 0;
let nativeScanFocused = 0;
let nativeScanBusy = false;
async function refreshNativeGridForScan(albumId: number) {
  if (!nativeGridOn.value || !albumId || nativeScanBusy || performance.now() - nativeScanRefreshAt < 1000) return;
  nativeScanBusy = true;
  try {
    const focus = nativeScanFocused !== albumId && Number(libConfig.album.id || 0) === albumId
      ? ((await getAlbum(albumId)) as any)?.path || null : null;
    if ((await nativeGridRefresh(focus)) && focus) nativeScanFocused = albumId;
  } finally {
    nativeScanBusy = false;
    nativeScanRefreshAt = performance.now();
  }
}

// LAP-062: People/Folders drawn by the native grid window, which has its own headers.
const nativeGridOn = computed(() => config.settings.grid.nativeGrid === true && currentQuerySource.value === 'query'
  && !isFilmstripView.value
  && (isPeopleAllQuery() || isAlbumThumbnailView.value || isCalendarDateSections.value));
// Build 43: Calendar in date sections (Day / Month / Quarter / Year) draws through the native grid
// too, so a Timeline jump paints in one frame as People and Folders do.
const isCalendarDateSections = computed(() => config.main.sidebarIndex === SIDEBAR.CALENDAR && !isCollectionPane.value
  && tempViewMode.value === 'none' && !isFilmstripView.value && groupedModeActive.value
  && ([GROUP.DAY, GROUP.MONTH, GROUP.QUARTER, GROUP.YEAR] as number[]).includes(Number(effectiveGroupBy.value)));

// The native grid draws at the tile size it was shown with. Send it again whenever the page's
// size changes (the window's saved size restored after startup, a resize, zoom), at most every
// 150 ms, so the native tiles always match the page's column count.
let nativeGridShown: { params: any; libraryId: string; tile: number } | null = null;
let nativeGridReady: Promise<void> = Promise.resolve();
let nativeGridRetileTimer: ReturnType<typeof setTimeout> | null = null;
let nativeGridRetiledAt = 0;
function showNativeGrid(params: any, libraryId: string, initialRowIndex?: number, initialPosition: any = null) {
  // Face crops at the size the page's tiles request, so both share the face cache.
  const faceSize = gridSize.value * window.devicePixelRatio <= 128 ? 128 : config.settings.thumbnailSize;
  nativeGridShown = { params, libraryId, tile: gridSize.value };
  nativeGridReady = nativeGridShow(params, gridSize.value, faceSize, libraryId, initialRowIndex, initialPosition).then(() => {
    // A repaint/retile keeps its viewport; only navigation reveals the selection.
    if (nativeGridOn.value) return nativeGridSelect(selectedItemIndex.value, false);
  });
}
function syncNativeGridSelection() {
  if (nativeGridOn.value) void nativeGridSelect(selectedItemIndex.value);
}
watch(selectedItemIndex, syncNativeGridSelection);
watch(nativeGridOn, (on) => { if (!on) nativeGridShown = null; });
onBeforeUnmount(() => { if (nativeGridRetileTimer) clearTimeout(nativeGridRetileTimer); nativeGridShown = null; });
watch(gridSize, () => {
  if (!nativeGridShown || nativeGridRetileTimer) return;
  nativeGridRetileTimer = setTimeout(() => {
    nativeGridRetileTimer = null;
    if (!nativeGridOn.value || !nativeGridShown || Math.abs(gridSize.value - nativeGridShown.tile) < 0.5) return;
    nativeGridRetiledAt = performance.now();
    showNativeGrid(nativeGridShown.params, nativeGridShown.libraryId);
  }, Math.max(0, nativeGridRetiledAt + 150 - performance.now()));

// The page's review state goes to the native grid for every person it has loaded: pending
// suggestions, and faces ignored this session (dimmed with Undo). Only changes are sent.
const nativeMarksSent = new Map<number, string>();
watch(() => nativeGridOn.value
  ? [...personFaces.people].filter(([id]) => id > 0).map(([id, s]) => [id, [...s.suggestions.keys()], [...s.sessionIgnored]] as const)
  : null, (people) => {
  if (!people) return;
  const present = new Set(people.map(([id]) => id));
  const reset = [...nativeMarksSent.keys()].some((id) => !present.has(id));
  if (reset) nativeMarksSent.clear();
  const marks: Record<number, { suggested: number[]; dimmed: number[] }> = {};
  for (const [id, suggested, dimmed] of people) {
    const key = JSON.stringify([suggested, dimmed]);
    if (nativeMarksSent.get(id) === key) continue;
    nativeMarksSent.set(id, key);
    marks[id] = { suggested, dimmed };
  }
  if (reset || Object.keys(marks).length) void nativeGridMarks(marks, reset);
});
});

function startupFolderRowOffset(groups: any[], position: any, folderPath: string) {
  const target = groups.find((g: any) => String(g.groupId) === String(position?.folderPath || folderPath))
    || groups.find((g: any) => !Number(g.groupId));
  if (!target) return null;
  return Math.max(Number(target.rowIndex), Number(target.rowIndex) + 1 + Number(position?.itemIndex || 0) - 8);
}

async function initializeGroupedFileList(requestId: number) {
  if (!isGroupingSupportedForCurrentView()) {
    resetGroupingState();
    return false;
  }

  if (effectiveGroupBy.value === GROUP.FOLDER) {
    await ensureFolderGroupRoots();
  }

  const initialLimit = (isPeopleAllQuery() || isAlbumThumbnailView.value)
    ? Math.max(1, Math.min(selectionChunkSize.value, Math.max(32, visibleItemCount.value)))
    : selectionChunkSize.value;
  const openingFolders = isFoldersAllQuery() && !uiStore.startupContentReady;
  // The continuous list starts with People; startup needs the saved folder's rows instead.
  const groupedResult = await getCurrentGroupedQueryRows(0, openingFolders ? 0 : initialLimit);
  if (requestId !== currentContentRequestId) return true;
  if (!groupedResult) {
    resetGroupingState();
    return false;
  }

  const normalized = normalizeGroupedRowsResult(groupedResult);
  const keepPeopleRows = (isPeopleAllQuery() || isFoldersAllQuery()) && groupedModeActive.value
    && pendingKeepPeopleRows;
  const previousGroups = keepPeopleRows ? groupedTimelineGroups.value : [];
  const previousRows = keepPeopleRows ? groupedRows.value : [];
  const previousThumbByFileId = new Map<number, string>();
  if (keepPeopleRows) {
    for (const item of fileList.value) {
      const fid = Number(item?.id || 0);
      if (fid > 0 && item?.thumbnail) previousThumbByFileId.set(fid, item.thumbnail);
    }
    for (const row of previousRows) {
      const fid = Number(row?.file?.id || 0);
      if (fid > 0 && row?.file?.thumbnail) previousThumbByFileId.set(fid, row.file.thumbnail);
    }
  }
  preservedThumbByFileId.clear();
  for (const [fid, thumb] of previousThumbByFileId) {
    preservedThumbByFileId.set(fid, thumb);
  }

  const savedVisibleRange = { ...lastVisibleRange };
  let visibleResult: any = null;
  let visibleOffset = 0;
  let visibleLimit = 0;
  if (keepPeopleRows) {
    if (savedVisibleRange.start >= 0 && savedVisibleRange.end >= savedVisibleRange.start) {
      visibleOffset = Math.max(0, savedVisibleRange.start - 2);
      visibleLimit = Math.max(selectionChunkSize.value, savedVisibleRange.end - savedVisibleRange.start + 16);
    } else if (isFoldersAllQuery() && libConfig.album.folderPath) {
      const activeGroup = normalized.groups.find((g: any) => String(g.groupId) === String(libConfig.album.folderPath));
      if (activeGroup) {
        visibleOffset = Math.max(0, Number(activeGroup.rowIndex || 0));
        visibleLimit = Math.max(selectionChunkSize.value, Number(activeGroup.count || 0) + 4);
      }
    }
    if (visibleLimit > 0) {
      visibleResult = await getCurrentGroupedQueryRows(visibleOffset, visibleLimit);
      if (requestId !== currentContentRequestId) return true;
    }
  }
  const restackIds = [...pendingRestackPersonIds];
  pendingRestackPersonIds.clear();
  const restackOrders = new Map<string, number[]>();
  if (keepPeopleRows) {
    for (const id of restackIds) {
      groupFileIdsCache.delete(id);
      if (normalized.groups.some((group: any) => group.groupId === id)) {
        restackOrders.set(id, await getCachedGroupFileIds(id));
      }
    }
  }
  if (requestId !== currentContentRequestId) return true;
  if (!keepPeopleRows) clearSelectionForFileListUpdate();
  groupedModeActive.value = true;
  groupedTimelineGroups.value = normalized.groups;
  totalFileCount.value = normalized.totalItemCount;
  totalRowCount.value = normalized.totalRowCount;
  totalFileSize.value = normalized.totalSize;
  contentCountIsAuthoritative.value = true;
  const updateDateRange = () => {
    if (requestId !== currentContentRequestId) return;
    void getCurrentQueryCountAndSum().then(result => {
      if (result && requestId === currentContentRequestId) {
        totalDateRange.value = { count: result[0], min: result[2] ?? null, max: result[3] ?? null };
      }
    }).catch(() => {});
  };
  if (uiStore.startupPresented === false) {
    const stop = watch(() => uiStore.startupPresented, shown => {
      if (shown) { stop(); updateDateRange(); }
    });
  } else updateDateRange();
  if (!keepPeopleRows) scrollPosition.value = 0;
  timelineData.value = [];
  groupedRows.value = createVirtualFileSlots(totalRowCount.value);

  for (const group of normalized.groups) {
    const rowIndex = Number(group.rowIndex || 0);
    if (rowIndex < 0 || rowIndex >= groupedRows.value.length) continue;
    groupedRows.value[rowIndex] = createGroupHeaderRow(group);
    if (group.groupId) {
      groupMetaMap.set(group.groupId, {
        count: Number(group.count || 0),
        size: Number(group.size || 0),
      });
      updateGroupSelectedCount(group.groupId, 0);
      updateGroupSelectedSize(group.groupId, 0);
    }
  }

  fileList.value = Array.from({ length: totalFileCount.value }).map((_, i) => ({
    id: `ph-${i}`,
    isPlaceholder: true,
    name: '',
    size: 0,
  }));

  // Learning adds rows at the end of a person's section. Keep loaded tiles,
  // including their thumbnails, while shifting later sections to their new indices.
  if (keepPeopleRows) {
    peopleFileIndexes.clear();
    for (const previous of previousGroups) {
      const group = normalized.groups.find((item: any) => item.groupId === previous.groupId);
      if (!group) continue;
      const oldHeader = Number(previous.rowIndex);
      const newHeader = Number(group.rowIndex);
      const oldGroupIndex = previousGroups.indexOf(previous);
      const newGroupIndex = normalized.groups.indexOf(group);
      const fileShift = newHeader - oldHeader - (newGroupIndex - oldGroupIndex);
      const order = restackOrders.get(String(group.groupId));
      const loaded = new Map<number, any>();
      if (order) {
        for (let offset = 1; offset <= Number(previous.count); offset++) {
          const row = previousRows[oldHeader + offset];
          if (isItemRow(row) && row.file && !row.isPlaceholder) loaded.set(Number(row.file.id), row);
        }
      }
      for (let offset = 1; offset <= (order ? Number(group.count) : Math.min(Number(previous.count), Number(group.count))); offset++) {
        const row = order ? loaded.get(order[offset - 1]) : previousRows[oldHeader + offset];
        if (!isItemRow(row) || !row.file || row.isPlaceholder) continue;
        const fileIndex = order ? newHeader - newGroupIndex + offset - 1 : Number(row.file_index) + fileShift;
        groupedRows.value[newHeader + offset] = { ...row, file_index: fileIndex };
        fileList.value[fileIndex] = row.file;
        notePeopleFileIndex(Number(row.file.id), fileIndex);
      }
    }
  }

  if (!keepPeopleRows && isFoldersAllQuery() && startupFolderPosition) {
    const savedGroup = normalized.groups.find((g: any) => String(g.groupId) === startupFolderPosition.folderPath);
    const ids = savedGroup ? await getCachedGroupFileIds(startupFolderPosition.folderPath) : [];
    startupFolderPosition = savedGroup ? resolveFolderPosition(startupFolderPosition, ids) : null;
    if (requestId !== currentContentRequestId) return true;
    folderViewportPosition.value = startupFolderPosition;
    if (savedGroup && startupFolderPosition) {
      applyFolderSection(savedGroup);
      const selected = ids.indexOf(startupFolderPosition.selectedFileId);
      pendingInitialSelectedIndex = getGroupedFileIndexForRowIndex(Number(savedGroup.rowIndex) + 1 + (selected >= 0 ? selected : startupFolderPosition.itemIndex ?? 0));
      hasRestoredInitialSelection = false;
    }
  }
  let initialOffset = 0;
  let initialRows = normalized.rows;
  if (openingFolders) {
    const offset = startupFolderRowOffset(normalized.groups, startupFolderPosition, libConfig.album.folderPath);
    if (offset !== null) {
      initialOffset = offset;
      const destination = await getCurrentGroupedQueryRows(initialOffset, initialLimit);
      if (requestId !== currentContentRequestId) return true;
      initialRows = normalizeGroupedRowsResult(destination).rows;
    }
  }
  const initialFiles = applyGroupedRows(initialRows, initialOffset);
  // LAP-062: the native grid draws People/Folders from the same query. Shown once the rows are in
  // the page, which brings in its scroll bar: the width measured then is the one it keeps, so
  // the first native frame already has the tile size the page settles on.
  if (nativeGridOn.value) {
    await nextTick();
    if (requestId !== currentContentRequestId) return true;
    const box = gridScrollContainerRef.value?.getBoundingClientRect();
    if (box && box.width > 0) containerWidth.value = box.width;
    nativeTopSection.value = null; // a new view: its top section is reported afresh
    const initialFolder = isFoldersAllQuery() && !keepPeopleRows
      ? normalized.groups.find((g: any) => String(g.groupId) === String(startupFolderPosition?.folderPath || libConfig.album.folderPath))
        || normalized.groups.find((g: any) => !Number(g.groupId))
      : null;
    showNativeGrid(getGroupingQueryParams(), getThumbLibraryId(), initialFolder?.rowIndex, startupFolderPosition);
  }
  if (visibleResult) {
    const visibleFiles = applyGroupedRows(normalizeGroupedRowsResult(visibleResult).rows, visibleOffset);
    initialFiles.push(...visibleFiles);
  }
  if (initialFiles.length > 0) {
    await getFileListThumb(initialFiles);
  }
  await nextTick();
  gridViewRef.value?.refreshLayout?.();
  markDedupSourceUpdated(requestId);
  if (!keepPeopleRows) restoreInitialSelectionIfNeeded();
  restoreScrollAfterRefresh();
  if (totalFileCount.value === 0) {
    openImageViewer(0, false, true);
  }
  if (keepPeopleRows && savedVisibleRange.start >= 0 && savedVisibleRange.end >= savedVisibleRange.start) {
    lastVisibleRange = savedVisibleRange;
  } else {
    lastVisibleRange = { start: -1, end: -1 };
  }
  visibleRangeSeqId++;
  return true;
}

async function hydrateRangeForSelection(startIndex: number, endIndex: number) {
  if (fileList.value.length === 0 || endIndex <= startIndex) return true;
  const requestId = currentContentRequestId;
  const chunkSize = selectionChunkSize.value;
  const cappedStart = Math.max(0, Math.min(startIndex, fileList.value.length));
  const cappedEnd = Math.max(cappedStart, Math.min(endIndex, fileList.value.length));
  let hydratedPlaceholders = false;
  isProcessing.value = true;

  try {
    const firstChunkStart = Math.floor(cappedStart / chunkSize) * chunkSize;
    for (let chunkStart = firstChunkStart; chunkStart < cappedEnd; chunkStart += chunkSize) {
      if (requestId !== currentContentRequestId) return false;
      const chunkEnd = Math.min(cappedEnd, chunkStart + chunkSize);
      const selectionStart = Math.max(cappedStart, chunkStart);
      const needsLoad = fileList.value
        .slice(selectionStart, chunkEnd)
        .some(isPendingFileItem);
      if (!needsLoad) continue;

      const loadedFiles = await getCurrentQueryFiles(chunkStart, chunkSize);
      if (!loadedFiles || loadedFiles.length === 0) return false;
      hydratedPlaceholders = true;

      for (let i = 0; i < loadedFiles.length; i++) {
        const targetIndex = chunkStart + i;
        if (targetIndex >= fileList.value.length || targetIndex >= cappedEnd) break;
        if (targetIndex < cappedStart) continue;
        const existingItem = fileList.value[targetIndex];
        const fileId = Number(loadedFiles[i]?.id || 0);
        const isSelected = Boolean(existingItem?.isSelected) || (fileId > 0 && selectedFileIds.has(fileId));
        fileList.value[targetIndex] = {
          ...loadedFiles[i],
          isSelected,
          rotate: existingItem?.rotate || loadedFiles[i].rotate || 0,
        };
        if (isSelected && fileId > 0 && !selectedFileIds.has(fileId)) {
          selectedFileIds.add(fileId);
          applySelectionDelta(fileList.value[targetIndex], 1);
        }
      }
      if (fileList.value.slice(selectionStart, chunkEnd).some(isPendingFileItem)) {
        return false;
      }
    }
    return requestId === currentContentRequestId;
  } catch (err) {
    console.error('hydrateRangeForSelection error:', err);
    return false;
  } finally {
    isProcessing.value = false;
    if (hydratedPlaceholders) {
      scheduleLayoutRefresh();
    }
  }
}

async function hydrateSelectedFilesByIds() {
  if (selectedFileIds.size === 0) return getActionableSelectedItems();

  const loadedSelectedItems = getActionableSelectedItems();
  const loadedIds = new Set(
    loadedSelectedItems
      .map(item => Number(item.id || 0))
      .filter(id => id > 0),
  );
  const missingIds = Array.from(selectedFileIds).filter(id => !loadedIds.has(id));
  if (missingIds.length === 0) return loadedSelectedItems;

  const hydratedItems: any[] = [...loadedSelectedItems];
  const missingIdSet = new Set(missingIds);
  const chunkSize = Math.max(1, selectionChunkSize.value);
  isProcessing.value = true;
  try {
    for (let start = 0; start < totalFileCount.value && missingIdSet.size > 0; start += chunkSize) {
      const files = await getCurrentQueryFiles(start, chunkSize);
      if (!Array.isArray(files)) return null;

      for (const file of files) {
        const fileId = Number(file?.id || 0);
        if (fileId <= 0 || !missingIdSet.has(fileId)) continue;
        hydratedItems.push({
          ...file,
          isSelected: true,
          rotate: file.rotate || 0,
        });
        missingIdSet.delete(fileId);
      }
    }
    return missingIdSet.size === 0 ? hydratedItems : null;
  } catch (err) {
    console.error('hydrateSelectedFilesByIds error:', err);
    return null;
  } finally {
    isProcessing.value = false;
  }
}

async function getActionableSelectedItemsForAction() {
  if (selectedFileIds.size > getActionableSelectedItems().length) {
    const hydratedItems = await hydrateSelectedFilesByIds();
    if (!hydratedItems) {
      toast.error(t('info_panel.selection_load_failed'));
      return null;
    }
    return hydratedItems;
  }

  const hasSelectedPlaceholders = fileList.value.some(
    item => item?.isSelected && item?.isPlaceholder,
  );
  if (hasSelectedPlaceholders && !await hydrateRangeForSelection(0, fileList.value.length)) {
    toast.error(t('info_panel.selection_load_failed'));
    return null;
  }
  return getActionableSelectedItems();
}

async function getSelectedItemsForClipboard(limit = 10) {
  if (selectedFileIds.size > 0 && getActionableSelectedItems().length < Math.min(selectedFileIds.size, limit)) {
    const hydratedItems = await hydrateSelectedFilesByIds();
    if (!hydratedItems) {
      toast.error(t('info_panel.selection_load_failed'));
      return null;
    }
    return hydratedItems.slice(0, limit);
  }

  const selectedItems: any[] = [];
  const chunkSize = Math.max(1, selectionChunkSize.value);

  for (let chunkStart = 0; chunkStart < fileList.value.length && selectedItems.length < limit; chunkStart += chunkSize) {
    const chunkEnd = Math.min(fileList.value.length, chunkStart + chunkSize);
    const chunk = fileList.value.slice(chunkStart, chunkEnd);
    if (chunk.some(item => item?.isSelected && item?.isPlaceholder)) {
      if (!await hydrateRangeForSelection(chunkStart, chunkEnd)) {
        toast.error(t('info_panel.selection_load_failed'));
        return null;
      }
    }
    for (let index = chunkStart; index < chunkEnd && selectedItems.length < limit; index++) {
      const item = fileList.value[index];
      if (item?.isSelected && isRealFileItem(item)) {
        selectedItems.push(item);
      }
    }
  }

  return selectedItems;
}

// Track last visible range to avoid redundant fetches
let lastVisibleRange = { start: -1, end: -1 };
let visibleRangeSeqId = 0;

// Keep decoded images near the current position, rather than warming the entire library.
const albumPreloadedImages = new Map<string, HTMLImageElement>();
let albumPreloadBytes = 0;
const albumPreloadCancels = new Set<() => void>();
let albumPreloadJob: Promise<void> = Promise.resolve();
let albumPreloadGeneration = 0;
let folderPrefetchTimer: ReturnType<typeof setTimeout> | undefined;
let folderPrefetchGeneration = 0;

function scheduleFolderPrefetch(paths: string[], delay: number) {
  clearTimeout(folderPrefetchTimer);
  const generation = ++folderPrefetchGeneration;
  const requestId = currentContentRequestId;
  folderPrefetchTimer = setTimeout(() => {
    if (!paths.length) return;
    // A newly targeted folder takes priority over old speculative ranges.
    // Cancel their decodes and skip their queued work before warming this folder.
    const preloadGeneration = ++albumPreloadGeneration;
    for (const cancel of [...albumPreloadCancels]) cancel();
    const seqId = visibleRangeSeqId;
    albumPreloadJob = albumPreloadJob.catch(() => {}).then(async () => {
      for (const path of paths) {
        if (preloadGeneration !== albumPreloadGeneration || generation !== folderPrefetchGeneration || seqId !== visibleRangeSeqId || requestId !== currentContentRequestId) return;
        const section = folderSectionIn(path);
        if (!section) continue;
        const start = Number(section.rowIndex) + 1;
        const screen = Math.max(120, Math.min(256, visibleItemCount.value + 2 * columnCount.value));
        await preloadAlbumRange(start, Math.min(totalRowCount.value, start + screen), false, seqId, requestId,
          () => generation === folderPrefetchGeneration);
      }
    }).catch(() => {});
  }, delay);
}

function scheduleNeighbourPrefetch(path: string) {
  const list = folderSections.list;
  const index = list.findIndex(section => section.path === path);
  scheduleFolderPrefetch(index < 0 ? [] : [1, -1].map(offset => list[index + offset]?.path).filter(Boolean), 250);
}

watch(hoveredFolder, path => scheduleFolderPrefetch(path ? [path] : [], 80));
watch(() => libConfig._libraryId, () => {
  folderPrefetchGeneration++;
  clearTimeout(folderPrefetchTimer);
  albumPreloadedImages.clear();
  albumPreloadBytes = 0;
  for (const cancel of [...albumPreloadCancels]) cancel();
});
onBeforeUnmount(() => {
  visibleRangeSeqId++;
  folderPrefetchGeneration++;
  clearTimeout(folderPrefetchTimer);
  for (const cancel of [...albumPreloadCancels]) cancel();
  albumPreloadedImages.clear();
  albumPreloadBytes = 0;
});

function albumPreloadRanges(start: number, end: number, previousStart: number, total: number) {
  const screen = Math.max(1, Math.min(120, end - start));
  const margin = Math.min(screen, Math.max(4, Math.ceil(screen / 4)));
  return start < previousStart
    ? [{ start: Math.max(0, start - screen), end: start, reverse: true },
       { start: end, end: Math.min(total, end + margin), reverse: false }]
    : [{ start: end, end: Math.min(total, end + screen), reverse: false },
       { start: Math.max(0, start - margin), end: start, reverse: true }];
}

async function preloadAlbumRange(start: number, end: number, reverse: boolean, seqId: number, requestId: number, stillWanted = () => true) {
  const generation = albumPreloadGeneration;
  const current = () => generation === albumPreloadGeneration && stillWanted() && seqId === visibleRangeSeqId && requestId === currentContentRequestId && isAlbumThumbnailView.value;
  if (start >= end || !current()) return;
  await fetchDataRange(start, end, reverse);
  if (!current()) return;
  const rows = gridRows.value.slice(start, end);
  if (reverse) rows.reverse();
  const urls = [...new Set(rows.map((row: any) => isItemRow(row) ? row.file : row)
    .filter((file: any) => isRealFileItem(file) && !(Number(file.face_person_id) > 0))
    .map((file: any) => file.thumbnail || getLapUrl(Number(file.id), false, config.settings.thumbnailSize, Number(file.modified_at || 0), file.edits)))];
  let next = 0;
  await Promise.all(Array.from({ length: Math.min(4, urls.length) }, async () => {
    while (current() && next < urls.length) {
      const url = urls[next++];
      const cached = albumPreloadedImages.get(url);
      if (cached) {
        albumPreloadedImages.delete(url);
        albumPreloadedImages.set(url, cached);
        continue;
      }
      await new Promise<void>((resolve) => {
        const image = new Image();
        image.fetchPriority = 'low';
        image.decoding = 'async';
        let finished = false;
        const timeout = setTimeout(() => cancel(), 5000);
        const cancel = () => { finish(false); image.removeAttribute('src'); };
        const finish = (ready: boolean) => {
          if (finished) return;
          finished = true;
          clearTimeout(timeout);
          image.onload = image.onerror = null;
          albumPreloadCancels.delete(cancel);
          if (ready && current()) {
            albumPreloadedImages.set(url, image);
            albumPreloadBytes += image.naturalWidth * image.naturalHeight * 4;
            while (albumPreloadedImages.size > 192 || albumPreloadBytes > 96 * 1024 * 1024) {
              const oldest = albumPreloadedImages.keys().next().value!;
              const evicted = albumPreloadedImages.get(oldest)!;
              albumPreloadBytes -= evicted.naturalWidth * evicted.naturalHeight * 4;
              albumPreloadedImages.delete(oldest);
            }
          }
          resolve();
        };
        albumPreloadCancels.add(cancel);
        image.onload = () => { void image.decode().then(() => finish(true), () => finish(false)); };
        image.onerror = () => finish(false);
        image.src = url;
      });
    }
  }));
}

async function fetchMissingVisibleThumbnails(startIndex: number, endIndex: number) {
  const rows = groupedModeActive.value
    ? gridRows.value.slice(startIndex, endIndex + 1)
    : fileList.value.slice(startIndex, endIndex + 1);
  const seen = new Set<number>();
  const files = rows
    .map((row: any) => isItemRow(row) ? row.file : row)
    .filter((file: any) => {
      if (!isRealFileItem(file) || file.thumbnail) return false;
      const fileId = Number(file.id || 0);
      if (fileId <= 0 || seen.has(fileId)) return false;
      seen.add(fileId);
      return true;
    });

  if (files.length > 0) {
    await getFileListThumb(files);
  }
}

function handleVisibleRangeUpdate({ startIndex, endIndex }: { startIndex: number, endIndex: number }) {
  if (!uiStore.startupContentReady && isFoldersAllQuery()) {
    startupVisibleRange = { startIndex, endIndex };
    return;
  }
  syncHistogramLens(startIndex);
  // Skip if the range hasn't changed significantly
  if (lastVisibleRange.start === startIndex && lastVisibleRange.end === endIndex) {
    void fetchMissingVisibleThumbnails(startIndex, endIndex);
    return;
  }

  const previousStart = lastVisibleRange.start;
  lastVisibleRange = { start: startIndex, end: endIndex };

  const buffer = Math.max(40, Math.min(visibleItemCount.value, 120));
  const seqId = ++visibleRangeSeqId;
  const preloadGeneration = ++albumPreloadGeneration;
  for (const cancel of [...albumPreloadCancels]) cancel();
  if (isAlbumThumbnailView.value) {
    const requestId = currentContentRequestId;
    void fetchDataRange(startIndex, endIndex).then(async () => {
      if (seqId !== visibleRangeSeqId || requestId !== currentContentRequestId) return;
      await fetchMissingVisibleThumbnails(startIndex, endIndex - 1);
      if (seqId !== visibleRangeSeqId || requestId !== currentContentRequestId) return;
      albumPreloadJob = albumPreloadJob.catch(() => {}).then(async () => {
        for (const range of albumPreloadRanges(startIndex, endIndex, previousStart, gridRows.value.length)) {
          if (preloadGeneration !== albumPreloadGeneration) return;
          await preloadAlbumRange(range.start, range.end, range.reverse, seqId, requestId);
        }
      }).catch(() => {});
    });
    return;
  }

  // Phase 1: viewport thumbnails first (immediately visible)
  fetchDataRange(startIndex, endIndex + 1).then(() => {
    if (seqId !== visibleRangeSeqId) return;
    fetchMissingVisibleThumbnails(startIndex, endIndex).then(() => {
      // People loads only what is on screen, except in the filmstrip, where the next photo
      // must be ready when the arrow key moves to it (LAP-064: steps stuck, preview blank).
      if (seqId !== visibleRangeSeqId || (isPeopleAllQuery() && !isFilmstripView.value)) return;

      // Phase 2: below viewport (most likely scroll direction)
      fetchDataRange(endIndex + 1, endIndex + 1 + buffer).then(() => {
        if (seqId !== visibleRangeSeqId) return;

        // Phase 3: above viewport (least likely, reverse: load closest to viewport first)
        fetchDataRange(Math.max(0, startIndex - buffer), startIndex, true);
      });
    });
  });
}

// get file list 
async function getFileList(
  {
    searchFileType = config.search.fileType, 
    sortType = config.search.sortType, 
    sortOrder = config.search.sortOrder, 
    searchFileName = '', 
    searchAllSubfolders = '',
    searchFolder = '', 
    startDate = 0,
    endDate = 0,
    calendarSort = config.settings.calendarSort,
    folderSort = config.settings.folderSort,
    categorySort = config.settings.categorySort,
    make = '',
    model = '', 
    lensMake = '',
    lensModel = '',
    locationAdmin1 = '', 
    locationName = '', 
    isFavorite = false, 
    rating = -1,
    cullingFlag = -1,
    tagId = 0,
    tagGroupId = 0,
    personId = 0,
    personSuggestions = false,
    personIgnored = false,
    personSince = 0,
    peopleAll = false,
    foldersAll = false,
    gpsMinLat = null,
    gpsMaxLat = null,
    gpsMinLon = null,
    gpsMaxLon = null
  } = {},
  requestId: number,
  sourceContext: { source: 'collection' | 'smart'; collectionId?: number | null; smartParams?: any } | null = null,
) { 
  const randomSeed = createRandomSeed();
  currentQuerySource.value = sourceContext?.source || 'query';
  currentSmartQueryParams.value = sourceContext?.source === 'smart'
    ? { ...sourceContext.smartParams, randomSeed }
    : null;
  currentCollectionId.value = sourceContext?.source === 'collection' ? sourceContext.collectionId || null : null;
  currentSearchFileIds.value = [];

  // Update current query params with all fields
  currentQueryParams.value = {
    searchFileType,
    sortType,
    sortOrder,
    randomSeed,
    searchFileName,
    searchAllSubfolders,
    searchFolder,
    startDate,
    endDate,
    calendarSort,
    folderSort,
    categorySort,
    make,
    model,
    lensMake,
    lensModel,
    locationAdmin1,
    locationName,
    isFavorite,
    rating,
    cullingFlag,
    tagId,
    tagGroupId,
    personId,
    personSuggestions,
    personIgnored,
    personSince,
    personFaceSort: Number(config.settings.personFaceSort || 0),
    peopleAll,
    peopleIncludeUnnamed: config.leftStack.unnamedCollapsed === false,
    minimumUnnamedSightings: config.settings.face?.minimumUnnamedSightings ?? 2,
    hideDuplicateUnnamed: config.settings.face?.hideDuplicateUnnamed ?? false,
    foldersAll,
    showHidden: Boolean(config.settings.showHiddenPictures),
    gpsMinLat,
    gpsMaxLat,
    gpsMinLon,
    gpsMaxLon,
  };

  if (sourceContext?.source === 'smart') {
    void refreshDedupSmartFileIds(requestId, currentSmartQueryParams.value);
  }

  // Set loading state
  isLoading.value = true;

  try {
    if (await initializeGroupedFileList(requestId)) return;

    // Get count and sum first
    const result = await getCurrentQueryCountAndSum();
    
    // Check if the request is still valid. 
    if (requestId !== currentContentRequestId) {
      return;
    }

    if (result) {
      clearSelectionForFileListUpdate();
      totalFileCount.value = result[0];
      totalFileSize.value = result[1];
      totalDateRange.value = { count: result[0], min: result[2] ?? null, max: result[3] ?? null };
      contentCountIsAuthoritative.value = true;
      
      // Get timeline data for date-based sorts
      getCurrentQueryTimeLine().then(data => {
        if (requestId === currentContentRequestId) {
          timelineData.value = data;
        }
      });
      
      // Initialize fileList with placeholders
      fileList.value = createVirtualFileSlots(totalFileCount.value);
      markDedupSourceUpdated(requestId);
      restoreInitialSelectionIfNeeded();
      restoreScrollAfterRefresh();
      if (totalFileCount.value === 0) {
        openImageViewer(0, false, true);
      }
      
      // Reset visible range tracking when changing views
      lastVisibleRange = { start: -1, end: -1 };
      visibleRangeSeqId++;
    } else {
      clearSelectionForFileListUpdate();
      clearContentRows();
      markDedupSourceUpdated(requestId);
      openImageViewer(0, false, true);
    }
  } catch (err) {
    console.error('getFileList error:', err);
    if (requestId === currentContentRequestId) {
      clearSelectionForFileListUpdate();
      clearContentRows();
      markDedupSourceUpdated(requestId);
      openImageViewer(0, false, true);
    }
  } finally {
    // Only clear loading state if this is still the active request
    if (requestId === currentContentRequestId) {
      isLoading.value = false;
      hasLoadedInitialResult.value = true;
      contentReady.value = true;
    }
  }
}

async function getMapSearchClusterFileList(fileIds: number[], gpsParams: Record<string, any>, requestId: number, exactMembers = false) {
  currentQuerySource.value = 'search';
  currentSmartQueryParams.value = null;
  currentCollectionId.value = null;
  currentQueryParams.value = gpsParams;
  isLoading.value = true;

  try {
    const files = await getFilesByIds(fileIds);
    if (requestId !== currentContentRequestId) return;

    const inCluster = (files || []).filter((file: any) => {
      if (!passesAlbumFilters(file)) return false;
      if (exactMembers) return true;
      if (file.gps_latitude == null || file.gps_longitude == null || file.gps_latitude === '' || file.gps_longitude === '') return false;
      const lat = Number(file.gps_latitude);
      const lon = Number(file.gps_longitude);
      if (!Number.isFinite(lat) || !Number.isFinite(lon)) return false;
      const lonMatches = gpsParams.gpsMinLon <= gpsParams.gpsMaxLon
        ? lon >= gpsParams.gpsMinLon && lon <= gpsParams.gpsMaxLon
        : lon >= gpsParams.gpsMinLon || lon <= gpsParams.gpsMaxLon;
      return lat >= gpsParams.gpsMinLat && lat <= gpsParams.gpsMaxLat && lonMatches;
    });

    clearSelectionForFileListUpdate();
    resetGroupingState();
    fileList.value = preserveLoadedThumbnails(inCluster);
    currentSearchFileIds.value = inCluster
      .map((file: any) => Number(file.id))
      .filter((id: number) => Number.isFinite(id) && id > 0);
    totalFileCount.value = inCluster.length;
    totalFileSize.value = inCluster.reduce((total: number, file: any) => total + Number(file.size || 0), 0);
    timelineData.value = [];
    markDedupSourceUpdated(requestId);
    restoreInitialSelectionIfNeeded();
    openImageViewer(0, false, true);
    lastVisibleRange = { start: -1, end: -1 };
    visibleRangeSeqId++;
  } catch (error) {
    console.error('getMapSearchClusterFileList error:', error);
    if (requestId === currentContentRequestId) showEmptyContent(requestId);
  } finally {
    if (requestId === currentContentRequestId) {
      isLoading.value = false;
      hasLoadedInitialResult.value = true;
      contentReady.value = true;
    }
  }
}

async function getCollectionFileList(collectionId: number, requestId: number) {
  currentQuerySource.value = 'collection';
  currentCollectionId.value = collectionId;
  currentSmartQueryParams.value = null;
  currentSearchFileIds.value = [];
  currentQueryParams.value = {
    ...currentQueryParams.value,
    searchFileType: config.search.fileType,
    sortType: config.search.sortType,
    sortOrder: config.search.sortOrder,
    randomSeed: createRandomSeed(),
    searchFileName: '',
    searchAllSubfolders: '',
    searchFolder: '',
    startDate: 0,
    endDate: 0,
    calendarSort: config.settings.calendarSort,
    folderSort: config.settings.folderSort,
    categorySort: config.settings.categorySort,
    make: '',
    model: '',
    lensMake: '',
    lensModel: '',
    locationAdmin1: '',
    locationName: '',
    isFavorite: false,
    rating: -1,
    tagId: 0,
    tagGroupId: 0,
    personId: 0,
  };

  isLoading.value = true;

  try {
    if (await initializeGroupedFileList(requestId)) return;

    const result = await getCurrentQueryCountAndSum();
    if (requestId !== currentContentRequestId) return;

    if (result) {
      clearSelectionForFileListUpdate();
      resetGroupingState();
      totalFileCount.value = result[0];
      totalFileSize.value = result[1];
      totalDateRange.value = { count: result[0], min: result[2] ?? null, max: result[3] ?? null };
      contentCountIsAuthoritative.value = true;
      timelineData.value = [];

      fileList.value = createVirtualFileSlots(totalFileCount.value);
      markDedupSourceUpdated(requestId);
      restoreInitialSelectionIfNeeded();
      restoreScrollAfterRefresh();
      if (totalFileCount.value === 0) {
        openImageViewer(0, false, true);
      }

      lastVisibleRange = { start: -1, end: -1 };
      visibleRangeSeqId++;
    } else {
      clearSelectionForFileListUpdate();
      clearContentRows();
      markDedupSourceUpdated(requestId);
      openImageViewer(0, false, true);
    }
  } catch (err) {
    console.error('getCollectionFileList error:', err);
    if (requestId === currentContentRequestId) {
      clearSelectionForFileListUpdate();
      clearContentRows();
      markDedupSourceUpdated(requestId);
      openImageViewer(0, false, true);
    }
  } finally {
    if (requestId === currentContentRequestId) {
      isLoading.value = false;
      hasLoadedInitialResult.value = true;
      contentReady.value = true;
    }
  }
}

async function getSmartFileList(smartAlbum: any, requestId: number) {
  const query = smartAlbum?.query;
  const rules = Array.isArray(query?.rules) ? query.rules : [];
  if (!query || rules.length === 0) {
    showEmptyContent(requestId);
    return;
  }

  currentQuerySource.value = 'smart';
  currentCollectionId.value = null;
  currentSearchFileIds.value = [];
  dedupSmartFileIds.value = null;
  currentSmartQueryParams.value = {
    version: Number(query.version || 1),
    match: query.match === 'any' ? 'any' : 'all',
    rules,
    sortType: Number(smartAlbum?.sort?.type ?? 0),
    sortOrder: Number(smartAlbum?.sort?.order ?? 1),
    randomSeed: createRandomSeed(),
    folderSort: Number(config.settings.folderSort || 0),
    calendarSort: Number(config.settings.calendarSort || 0),
    categorySort: Number(config.settings.categorySort || 0),
    groupBy: effectiveGroupBy.value,
  };
  void refreshDedupSmartFileIds(requestId, currentSmartQueryParams.value);
  void updateSmartAlbumCover(smartAlbum, requestId);

  isLoading.value = true;

  try {
    if (await initializeGroupedFileList(requestId)) return;

    const result = await getCurrentQueryCountAndSum();
    if (requestId !== currentContentRequestId) return;

    if (result) {
      clearSelectionForFileListUpdate();
      totalFileCount.value = result[0];
      totalFileSize.value = result[1];
      totalDateRange.value = { count: result[0], min: result[2] ?? null, max: result[3] ?? null };
      contentCountIsAuthoritative.value = true;

      getCurrentQueryTimeLine().then(data => {
        if (requestId === currentContentRequestId) {
          timelineData.value = data;
        }
      });

      fileList.value = createVirtualFileSlots(totalFileCount.value);
      markDedupSourceUpdated(requestId);
      restoreInitialSelectionIfNeeded();
      restoreScrollAfterRefresh();
      if (totalFileCount.value === 0) {
        openImageViewer(0, false, true);
      }

      lastVisibleRange = { start: -1, end: -1 };
      visibleRangeSeqId++;
    } else {
      clearSelectionForFileListUpdate();
      clearContentRows();
      markDedupSourceUpdated(requestId);
      openImageViewer(0, false, true);
    }
  } catch (err) {
    console.error('getSmartFileList error:', err);
    if (requestId === currentContentRequestId) {
      clearSelectionForFileListUpdate();
      clearContentRows();
      markDedupSourceUpdated(requestId);
      openImageViewer(0, false, true);
    }
  } finally {
    if (requestId === currentContentRequestId) {
      isLoading.value = false;
      hasLoadedInitialResult.value = true;
      contentReady.value = true;
    }
  }
}

async function updateSmartAlbumCover(smartAlbum: any, requestId: number) {
  const result = await getSmartQueryFiles(currentSmartQueryParams.value, 0, 1);
  if (
    requestId !== currentContentRequestId ||
    libConfig.smartAlbum.type !== 'custom' ||
    String(libConfig.smartAlbum.id) !== String(smartAlbum?.id)
  ) return;

  const firstFile = Array.isArray(result) ? result[0] : result?.files?.[0];
  const coverFileId = Number(firstFile?.id || 0) || null;
  const albums = [...(libConfig.smartAlbums || [])];
  const albumIndex = albums.findIndex((album: any) => String(album.id) === String(smartAlbum?.id));
  if (albumIndex < 0 || Number(albums[albumIndex].coverFileId || 0) === Number(coverFileId || 0)) return;

  albums[albumIndex] = {
    ...albums[albumIndex],
    coverFileId,
  };
  libConfig.smartAlbums = albums;
}

async function getImageSearchFileList(
  searchText: string,
  fileId: number,
  requestId: number,
  thresholdOverride?: number,
) {
  const thresholdIndex = config.settings.imageSearch.thresholdIndex;
  const threshold = thresholdOverride
    ?? (fileId > 0
      ? config.similarImageSearchThreshold
      : config.imageSearchThresholds[thresholdIndex]);
  currentQuerySource.value = 'search';
  currentSmartQueryParams.value = null;
  currentImageSearchParams.value = {
    searchText,
    fileId,
    threshold,
    fileType: tempViewMode.value === 'similar' ? 0 : Number(config.search.fileType || 0),
  };
  currentCollectionId.value = null;
  currentSearchFileIds.value = [];
  imageSearchError.value = false;
  imageSearchLanguageUnsupported.value = false;

  // set loading state
  isLoading.value = true;
  timelineData.value = []; // reset timeline data

  try {
    // Check if the request is still valid. 
    if (requestId !== currentContentRequestId) {
      return;
    }

    const result = await searchSimilarImages(currentImageSearchParams.value);
    if (requestId !== currentContentRequestId) return;

    if (result) {
      clearSelectionForFileListUpdate();
      resetGroupingState();
      fileList.value = preserveLoadedThumbnails(result.filter(passesAlbumFilters));
      contentCountIsAuthoritative.value = true;
      currentSearchFileIds.value = fileList.value
        .map(file => Number(file.id))
        .filter(id => Number.isFinite(id) && id > 0);
      totalFileCount.value = fileList.value.length;
      totalFileSize.value = fileList.value.reduce((total, file) => total + file.size, 0);
      markDedupSourceUpdated(requestId);
      restoreInitialSelectionIfNeeded();
      openImageViewer(0, false, true);

      // Reset visible range tracking when changing views
      lastVisibleRange = { start: -1, end: -1 };
      visibleRangeSeqId++;

      // Thumbnail loading is driven by visible-range updates. Avoid requesting
      // every semantic-search result before the user scrolls to it.
    } else {
      clearSelectionForFileListUpdate();
      clearContentRows();
      totalFileCount.value = 0;
      totalFileSize.value = 0;
      markDedupSourceUpdated(requestId);
    }
  } catch (err) {
    console.error('getImageSearchFileList error:', err);
    if (requestId === currentContentRequestId) {
      imageSearchError.value = true;
      clearSelectionForFileListUpdate();
      clearContentRows();
      totalFileCount.value = 0;
      totalFileSize.value = 0;
      markDedupSourceUpdated(requestId);
    }
  } finally {
    // Only clear loading state if this is still the active request
    if (requestId === currentContentRequestId) {
      isLoading.value = false;
      hasLoadedInitialResult.value = true;
      contentReady.value = true;
    }
  }
}

async function getUnifiedSearchFileList(searchText: string, requestId: number, retryCancelled = false): Promise<void> {
  const revision = plainSearchRevision();
  const isCurrent = () => requestId === currentContentRequestId && revision === plainSearchRevision();
  const tokens = libConfig.search.searchTokens || [];
  const sharedFilters = normalizeSearchFilters(tokens);
  const hasScope = tokens.some((token: any) => token.type === 'scope');
  const rawText = tokens.length > 0
    ? tokens.filter((token: any) => token.type === 'raw').map((token: any) => token.value).join(' ')
    : searchText;
  const textParams = {
    searchFileType: tokens.some((token: any) => token.type === 'ids' || token.type === 'id') ? 0 : config.search.fileType,
    sortType: 3,
    sortOrder: 0,
    searchFileName: tokens.length > 0 ? '' : searchText,
    searchTokens: tokens.map((token: any) => ({ token_type: token.type, value: token.value })),
    searchAllSubfolders: '',
    searchFolder: '',
    startDate: 0,
    endDate: 0,
    calendarSort: config.settings.calendarSort,
    folderSort: config.settings.folderSort,
    categorySort: config.settings.categorySort,
    make: '',
    model: '',
    lensMake: '',
    lensModel: '',
    locationAdmin1: '',
    locationName: '',
    isFavorite: false,
    rating: -1,
    tagId: 0,
    tagGroupId: 0,
    personId: 0,
    groupBy: 0,
  };
  currentQueryParams.value = textParams;
  currentQuerySource.value = 'search';
  currentSmartQueryParams.value = null;
  currentCollectionId.value = null;
  if (!fileList.value.length) currentSearchFileIds.value = [];
  currentImageSearchParams.value = {
    searchText: rawText,
    fileId: 0,
    threshold: config.imageSearchThresholds[config.settings.imageSearch.thresholdIndex],
    fileType: Number(config.search.fileType || 0),
  };
  imageSearchError.value = false;
  const isDefaultModelUnsupportedLanguage =
    sharedFilters !== null && !hasScope && hasNonLatinLetters(rawText);
  const canSearchVisually = sharedFilters !== null && !hasScope && !isDefaultModelUnsupportedLanguage && rawText.trim().length > 0;
  imageSearchLanguageUnsupported.value = isDefaultModelUnsupportedLanguage;
  isLoading.value = true;
  timelineData.value = [];
  const publishResults = (textResult: any[], visualResult: any[], append = false) => {
    if (!isCurrent()) return;
    const sections = partitionTextMatches((Array.isArray(textResult) ? textResult : []).filter(passesAlbumFilters));
    const textMatches = sections.ordered;
    const textIds = new Set((append ? fileList.value : textMatches).map((file: any) => Number(file.id)));
    const visualMatches = (Array.isArray(visualResult) ? visualResult : [])
      .filter((file: any) => !textIds.has(Number(file.id)))
      .filter(passesAlbumFilters);
    const files = preserveLoadedThumbnails([...textMatches, ...visualMatches]);
    contentCountIsAuthoritative.value = !canSearchVisually || append;

    const previousCount = append ? fileList.value.length : 0;
    if (append) {
      fileList.value.push(...files);
    } else {
      clearSelectionForFileListUpdate();
      resetGroupingState();
      fileList.value = files;
    }
    currentSearchFileIds.value = [...(append ? currentSearchFileIds.value : []), ...files
      .map(file => Number(file.id))
      .filter(id => Number.isFinite(id) && id > 0)];
    totalFileCount.value = fileList.value.length;
    totalFileSize.value = (append ? totalFileSize.value : 0) + files.reduce((total, file) => total + Number(file.size || 0), 0);

    const groups = isFilmstripView.value ? [] : [
      sections.text.length > 0
        ? {
            id: 'search-text',
            label: !rawText.trim() && tokens.some((token: any) => ['person', 'tag', 'scene', 'object', 'text', 'ocr'].includes(token.type))
              ? [...new Set(tokens.filter((token: any) => ['person', 'tag', 'scene', 'object', 'text', 'ocr'].includes(token.type)).map((token: any) => ({ person: 'Person', tag: 'Tag', scene: 'Scene', object: 'Object', text: 'Text (OCR)', ocr: 'Text (OCR)' } as Record<string, string>)[token.type]))].join(' + ') + ' matches'
              : localeMsg.value.search.text_matches,
            icon: IconFileSearch,
            files: sections.text,
            countLabel: String(sections.text.length),
          }
        : null,
      sections.camera.length > 0
        ? { id: 'search-camera', label: 'Camera metadata matches', icon: IconFileSearch,
            files: sections.camera, countLabel: String(sections.camera.length) }
        : null,
      visualMatches.length > 0
        ? {
            id: 'search-visual',
            label: localeMsg.value.search.semantic_matches,
            icon: IconPhotoSearch,
            files: visualMatches,
            countLabel: String(visualMatches.length),
          }
        : null,
    ].filter(Boolean) as Array<{ id: string; label: string; icon: any; files: any[]; countLabel: string }>;

    let fileIndex = previousCount;
    const nextRows = append ? [...groupedRows.value] : [];
    for (const group of groups) {
      const rowIndex = nextRows.length;
      const size = group.files.reduce((total, file) => total + Number(file.size || 0), 0);
      nextRows.push({
        type: 'group',
        id: `group-row-${group.id}`,
        group_id: group.id,
        label: group.label,
        notice: group.id === 'search-visual'
          ? localeMsg.value.search.semantic_notice || 'Approximate — not a confirmed location.'
          : undefined,
        icon: group.icon,
        count: group.files.length,
        countLabel: group.countLabel,
        size,
      });
      groupedTimelineGroups.value.push({
        groupId: group.id,
        label: group.label,
        icon: group.icon,
        count: group.files.length,
        size,
        rowIndex,
      });
      groupMetaMap.set(group.id, { count: group.files.length, size });
      groupFileIdsCache.set(group.id, group.files.map(file => Number(file.id)));

      for (let groupFileIndex = 0; groupFileIndex < group.files.length; groupFileIndex++) {
        // Always reference the reactive object stored in fileList. Thumbnail
        // updates made through the raw search result do not trigger a rerender.
        const loadedFile = fileList.value[fileIndex];
        const id = Number(loadedFile?.id || 0);
        if (id > 0) fileIdToGroupId.set(id, group.id);
        nextRows.push({
          type: 'item',
          id: `search-item-${group.id}-${id}`,
          group_id: group.id,
          file_index: fileIndex,
          file: loadedFile,
          isPlaceholder: Boolean(loadedFile?.isPlaceholder),
        });
        fileIndex++;
      }
    }

    groupedRows.value = nextRows;
    groupedModeActive.value = groupedRows.value.length > 0;
    totalRowCount.value = groupedRows.value.length;
    if (!append || previousCount === 0) {
      selectedItemIndex.value = fileList.value.length > 0 ? 0 : -1;
      scrollPosition.value = 0;
      openImageViewer(0, false, true);
    } else {
      void syncSelectionToImageViewer(selectedItemIndex.value);
    }
    markDedupSourceUpdated(requestId);

    // Search tiles load the indexed thumbnail directly; do not walk every
    // offscreen result through the no-op thumbnail batching loop.
    const waitingForPictures = !append && canSearchVisually && fileList.value.length === 0;
    isLoading.value = waitingForPictures;
    hasLoadedInitialResult.value = true;
    contentReady.value = !waitingForPictures;
    if (!append) {
      searchFirstPaint.value = true;
      void waitForContentLoadingPaint().then(waitForContentLoadingPaint).then(() => {
        if (isCurrent()) searchFirstPaint.value = false;
      });
    }
  };

  let textPublished = false;
  let completionHandled = false;
  const prepareVisiblePhotos = (files: any[]) => {
    const columns = columnCount.value;
    const rows = Math.ceil((containerHeight.value || 600) / (gridSize.value * .75 + 20)) + 1;
    return prepareSearchThumbnails(files, columns * rows, config.settings.thumbnailSize);
  };
  try {
    await waitForPlainSearchCancellation();
    if (!isCurrent()) return;
    if (hasScope && sharedFilters === null) throw new Error('This filter cannot be combined with category search');
    const args = { query: rawText, filters: sharedFilters || [], fileType: Number(config.search.fileType || 0), model: 0, initialLimit: 256 };
    const scope = tokens.find((token: any) => token.type === 'scope');
    const text = scope
      ? await invoke<any>('search_categories', {
          query: rawText, source: scope.value, fileType: Number(config.search.fileType || 0),
          filters: normalizeSearchFilters(tokens.filter((token: any) => token !== scope)) || [],
        })
      : sharedFilters === null
      ? { text_matches: await getQueryFiles(textParams, 0, 0).catch(error => { console.error('Text search failed:', error); return []; }) }
      : await invoke<any>('search_plain_photos', { ...args, phase: 'text' });
    if (!isCurrent()) return;
    const loadedText = new Map(text.text_matches.map((file: any) => [Number(file.id), file]));
    const rawMatchedText = Array.isArray(text.text_index)
      ? text.text_index.map(([id, taken_date, size, width, height, rotate, album_visible, file_type]: [number, number, number, number, number, number, boolean, number]) => loadedText.get(Number(id))
        || { id: Number(id), taken_date, size, width, height, rotate, album_visible, file_type, isPlaceholder: true })
      : text.text_matches;
    const metadataIds = new Set<number>(text.metadata_ids || []);
    const matchedText = rawMatchedText.map((file: any) => attachSearchReasons(file, text.match_reasons?.[file.id] || [], metadataIds.has(Number(file.id))));
    const inferredIds = new Set<number>(text.inferred_ids || []);
    const textMatches = matchedText.filter((file: any) => !inferredIds.has(Number(file.id)));
    const inferredMatches = matchedText.filter((file: any) => inferredIds.has(Number(file.id)));
    const visualTask = !canSearchVisually ? null
      : invoke<any>('search_plain_photos', {
        ...args, phase: 'visual', generation: text.generation, excludeIds: matchedText.map((file: any) => Number(file.id)),
      }).then(value => ({ value }), error => ({ error }));
    if (textMatches.some(passesAlbumFilters) || !visualTask) {
      await prepareVisiblePhotos(text.text_matches.filter((file: any) => !visualTask || !inferredIds.has(Number(file.id))));
      if (!isCurrent()) return;
      publishResults(textMatches, visualTask ? [] : inferredMatches);
      textPublished = true;
    }
    if (!visualTask) return;
    const result = await visualTask;
    if (!isCurrent()) return;
    if ('error' in result && String(result.error) === 'Search cancelled') throw result.error;
    const visual = 'error' in result
      ? { visual_matches: [], semantic_error: String(result.error) }
      : result.value;
    const visualMatches = [...inferredMatches, ...visual.visual_matches];
    await prepareVisiblePhotos([...(textPublished ? textMatches.slice(0, 128) : []), ...visualMatches]);
    if (!isCurrent()) return;
    imageSearchError.value = Boolean(visual.semantic_error);
    publishResults([], visualMatches, textPublished);
  } catch (error) {
    if (!isCurrent()) return;
    if (String(error) === 'Search cancelled') {
      completionHandled = true;
      if (!retryCancelled) await getUnifiedSearchFileList(searchText, requestId, true);
      else {
        if (!textPublished) publishResults([], []);
        imageSearchError.value = true;
        contentCountIsAuthoritative.value = false;
        isLoading.value = false;
        contentReady.value = true;
      }
      return;
    }
    console.error('Search failed:', error);
    if (!textPublished) publishResults([], []);
    imageSearchError.value = true;
  } finally {
    if (isCurrent() && !completionHandled) {
      isLoading.value = false;
      hasLoadedInitialResult.value = true;
      contentReady.value = true;
      contentCountIsAuthoritative.value = true;
      commitRequestedSidebarCount(totalFileCount.value);
    }
  }
}

let contentUpdateSeq = 0;

async function updateContent(force = false, preserveMultiSelection = selectMode.value) {
  cancelPlainSearch();
  cancelSearchThumbnailPreparation();
  searchFirstPaint.value = false;
  const updateSeq = ++contentUpdateSeq;
  const newIndex = config.main.sidebarIndex;
  const nextAlbumId = newIndex === SIDEBAR.ALBUM ? Number(libConfig.album.id || 0) : 0;
  const isCurrentAlbumIndexing =
    newIndex === SIDEBAR.ALBUM &&
    libConfig.activePane !== 'collection' &&
    !!libConfig.album.id &&
    libConfig.album.id > 0 &&
    Number(libConfig.index.albumQueue[0] || 0) === Number(libConfig.album.id);

  if (
    !force &&
    isScanStreamingMode.value &&
    isCurrentAlbumIndexing &&
    nextAlbumId > 0
  ) {
    enterScanStreamingMode(nextAlbumId);
    queueScanStreamingPull(nextAlbumId, Number(libConfig.index.discovered || 0));
    return;
  }

  // Reset temp view mode on any content update
  tempViewMode.value = 'none';
  showQuickView.value = false;
  isSlideShow.value = false;
  stopSlideShow();

  backupState.value = null;
  
  // Increment request ID to cancel any previous thumbnail generation and reset queue
  currentThumbRequestId++;
  const requestId = ++currentContentRequestId;

  contentReady.value = false;
  contentCountIsAuthoritative.value = false;
  imageSearchError.value = false;
  imageSearchLanguageUnsupported.value = false;
  isCurrentFolderExcluded.value = false;
  isCurrentFolderMissing.value = false;
  isCurrentFolderEmpty.value = false;

  if (preserveMultiSelection) {
    captureSelectionForFileListRefresh();
  } else {
    pendingSelectionRestore = null;
  }

  // Reset file list immediately to reflect UI change
  const keepingPeopleRows = (
    (isPeopleAllView.value && isPeopleAllLoaded())
    || (isFoldersAllView.value && isFoldersAllLoaded())
  ) && pendingKeepPeopleRows;
  const keepingSearchRows = newIndex === SIDEBAR.SEARCH && currentQuerySource.value === 'search' && fileList.value.length > 0;
  if (!keepingPeopleRows && !keepingSearchRows) clearSelectionForFileListUpdate();
  if (!keepingPeopleRows && !keepingSearchRows) clearContentRows();
  isLoading.value = true;

  await nextTick();
  if (updateSeq !== contentUpdateSeq) return; // superseded by a later updateContent call
  // Plain search can return before a frame. Start it immediately instead of
  // waiting for a separate loading frame before issuing the worker request.
  if (!keepingPeopleRows && newIndex !== SIDEBAR.SEARCH) await waitForContentLoadingPaint();
  if (requestId !== currentContentRequestId) return;

  if (libConfig.activePane === 'collection') {
    const collectionId = Number(libConfig.collection.selectedId || 0);
    if (collectionId <= 0) {
      contentTitle.value = localeMsg.value.collection.title;
      showEmptyContent(requestId);
      return;
    }

    const collections = await listCollections();
    const collection = Array.isArray(collections)
      ? collections.find((item: any) => Number(item.id) === collectionId)
      : null;
    if (!collection) {
      libConfig.collection.selectedId = null;
      contentTitle.value = localeMsg.value.collection.title;
      showEmptyContent(requestId);
      return;
    }

    contentTitle.value = collection.name || localeMsg.value.collection.title;
    getCollectionFileList(collectionId, requestId);
    return;
  }

  if(newIndex === SIDEBAR.LIBRARY) {
    switch ((libConfig.library as any).item) {
      case LIB_ITEM.FAV:
        contentTitle.value = localeMsg.value.favorite.files;
        getFileList({ isFavorite: true }, requestId);
        break;
      case LIB_ITEM.TODAY:
        contentTitle.value = localeMsg.value.library.on_this_day;
        getFileList({ startDate: -1, endDate: -1, calendarSort: DATE_SORT.TAKEN_DESC }, requestId);
        break;
      case LIB_ITEM.RATINGS:
        if (libConfig.rating.item === RATE.ALL) {
          contentTitle.value = `${localeMsg.value.rating.title} > ${localeMsg.value.rating.rated}`;
          getFileList({ rating: RATE.ALL }, requestId);
        } else if (libConfig.rating.item === RATE.UNRATED) {
          contentTitle.value = `${localeMsg.value.rating.title} > ${localeMsg.value.rating.unrated}`;
          getFileList({ rating: RATE.UNRATED }, requestId);
        } else if ((libConfig.rating.item || 0) > 0) {
          const rating = Number(libConfig.rating.item || 0);
          const key = ratingLabelKey(rating);
          contentTitle.value = `${localeMsg.value.rating.title} > ${key ? localeMsg.value.rating[key] : `${rating}★`}`;
          getFileList({ rating }, requestId);
        } else {
          contentTitle.value = localeMsg.value.rating.title;
          showEmptyContent(requestId);
        }
        break;
      case LIB_ITEM.CULLING: {
        const cullingItem = libConfig.culling.item;
        const label = cullingItem === CULLING.PICK
          ? localeMsg.value.culling.picks
          : cullingItem === CULLING.REJECT
            ? localeMsg.value.culling.rejected
            : localeMsg.value.culling.unreviewed;
        contentTitle.value = `${localeMsg.value.culling.title} > ${label}`;
        const cullingFlag = cullingItem === CULLING.PICK
          ? 1
          : cullingItem === CULLING.REJECT
            ? 2
            : 0;
        getFileList({ cullingFlag }, requestId);
        break;
      }
      case LIB_ITEM.SUBJECTS: {
        const smartId = libConfig.library.smartId;
        if (!smartId) {
          contentTitle.value = localeMsg.value.subject.title;
          showEmptyContent(requestId);
          break;
        }
        const smartTag = getSmartTagById(smartId);
        if (!smartTag) {
          contentTitle.value = localeMsg.value.subject.title;
          showEmptyContent(requestId);
          break;
        }
        const smartTagLabel = localeMsg.value.subject.items?.[smartTag.id] || smartTag.id;
        contentTitle.value = `${localeMsg.value.subject.title} > ${smartTagLabel}`;
        getImageSearchFileList(
          smartTag.prompt,
          0,
          requestId,
          smartTag.threshold ?? config.smartTagSearchThreshold,
        );
        break;
      }
      default:
        contentTitle.value = localeMsg.value.library.all_files;
        getFileList({}, requestId);
        break;
    }
  }
  else if(newIndex === SIDEBAR.ALBUM) {
    // Picasa Folders view: every folder with pictures in one continuous list. A folder
    // that is not in that list (no pictures of its own) keeps the single-folder view.
    const folderViewTarget = isFoldersAllView.value ? await resolveFolderViewTarget() : null;
    if (requestId !== currentContentRequestId) return;
    if (folderViewTarget !== null) {
      showFoldersAllView(folderViewTarget, requestId);
    } else if(libConfig.album.id === null) {
      contentTitle.value = "";
      showEmptyContent(requestId);
    } else if(libConfig.album.id === 0) {   // all files
      contentTitle.value = localeMsg.value.library.all_files;
      getFileList({}, requestId);
    } else {
      getAlbum(libConfig.album.id).then(async album => {
        if (requestId !== currentContentRequestId) return;
        if(album) {
          const wasInaccessible = album.is_accessible === false;
          album.is_accessible = await checkAlbumAccessibility(album.id);
          if (requestId !== currentContentRequestId) return;
          if (wasInaccessible && album.is_accessible !== false) {
            trustCachedThumbnailRequestId = currentThumbRequestId;
          }
          if(libConfig.album.selected) {     
            // album is selected, show all files including subfolders
            contentTitle.value = album.name;
            if (album.is_accessible === false) {
              if (requestId !== currentContentRequestId) return;
              isCurrentFolderMissing.value = true;
              showEmptyContent(requestId);
              return;
            }
            getFileList({ searchAllSubfolders: libConfig.album.folderPath }, requestId);
          } else {                        
            // folder is selected, show files in the folder
            const folderPath = libConfig.album.folderPath || "";
            const folderId = Number(libConfig.album.folderId || 0);
            if (!folderPath || !(await isDirectoryAccessible(folderPath))) {
              if (requestId !== currentContentRequestId) return;
              isCurrentFolderMissing.value = true;
              contentTitle.value = formatFolderBreadcrumb(folderPath, album.path);
              showEmptyContent(requestId);
              return;
            }
            getFolderSearchExcluded(folderPath).then(excluded => {
              if (requestId === currentContentRequestId) isCurrentFolderExcluded.value = !!excluded;
            });
            contentTitle.value = formatFolderBreadcrumb(folderPath, album.path);
            const folderNode = await fetchFolder(folderPath, false, config.settings.folderSort);
            if (requestId !== currentContentRequestId) return;
            selectedFolderHasChildren.value = Boolean(folderNode?.children?.length);
            const folderQueryParams = () => config.settings.showSubfolderFiles
              ? { searchAllSubfolders: folderPath }
              : { searchFolder: folderPath };
            const syncKey = `${album.id}:${folderId}:${folderPath}`;
            if (config.settings.processLibraryInBackground && folderId > 0 && folderPath && lastSyncedAlbumFolder !== syncKey) {
              lastSyncedAlbumFolder = syncKey;
              // Debounce: if a sync is already in-flight for this folder, reuse it.
              const existing = pendingFolderSyncs.get(folderId);
              const syncPromise = existing ?? syncAlbumFolderMtimes(album.id, folderId, folderPath);
              if (!existing) pendingFolderSyncs.set(folderId, syncPromise);
              syncPromise.then(syncResult => {
                if (pendingFolderSyncs.get(folderId) === syncPromise) {
                  pendingFolderSyncs.delete(folderId);
                }
                if (
                  requestId !== currentContentRequestId ||
                  config.main.sidebarIndex !== SIDEBAR.ALBUM ||
                  libConfig.album.folderId !== folderId ||
                  libConfig.album.folderPath !== folderPath
                ) return;
                if (syncResult?.current_folder_synced) {
                  console.log(
                    `folder sync: ${syncResult.new_file_count} new, ${syncResult.updated_file_count} updated, ${syncResult.deleted_file_count} deleted, ${syncResult.rename_count || 0} renamed`
                  );
                  const visibleRange = { ...lastVisibleRange };
                  const refreshRequestId = ++currentContentRequestId;
                  if (pendingInitialSelectedIndex < 0) {
                    pendingInitialSelectedIndex = selectedItemIndex.value;
                    hasRestoredInitialSelection = false;
                  }
                  getFileList(folderQueryParams(), refreshRequestId).then(() => {
                    if (
                      refreshRequestId !== currentContentRequestId ||
                      visibleRange.start < 0 ||
                      visibleRange.end <= visibleRange.start
                    ) return;
                    fetchDataRange(visibleRange.start, visibleRange.end + 1);
                  });
                }
              }).catch(error => {
                if (pendingFolderSyncs.get(folderId) === syncPromise) {
                  pendingFolderSyncs.delete(folderId);
                }
                console.error('folder sync failed:', error);
              });
            }
            getFileList(folderQueryParams(), requestId);
          }
        } else {
          contentTitle.value = "";
        }
      });
    }
  }
  else if(newIndex === SIDEBAR.SMART_ALBUM) {
    const smartAlbumType = libConfig.smartAlbum.type;
    const smartAlbumId = libConfig.smartAlbum.id;
    if (smartAlbumType === 'custom' && smartAlbumId) {
      const smartAlbum = (libConfig.smartAlbums || []).find((item: any) => item.id === smartAlbumId);
      if (smartAlbum) {
        contentTitle.value = smartAlbum.name || '';
        getSmartFileList(smartAlbum, requestId);
      } else {
        contentTitle.value = "";
        showEmptyContent(requestId);
      }
    } else {
      contentTitle.value = "";
      showEmptyContent(requestId);
    }
  }
  else if(newIndex === SIDEBAR.SEARCH) {
    if (libConfig.search.searchText) {
      contentTitle.value = localeMsg.value.search.title + ' - ' + libConfig.search.searchText;
      getUnifiedSearchFileList(libConfig.search.searchText, requestId);
    } else {
      contentTitle.value = localeMsg.value.search.title;
      showEmptyContent(requestId);
    }
  }
  else if(newIndex === SIDEBAR.CALENDAR) {
    if(libConfig.calendar.year === null || libConfig.calendar.year === undefined) {
      // All Dates (LAP-049): every photo in the library, whatever its folder, in date sections
      contentTitle.value = localeMsg.value.calendar?.all_dates || 'All Dates';
      getFileList({}, requestId);
    } else {
      if (libConfig.calendar.month === -1 && libConfig.calendar.quarter) {   // quarterly
        contentTitle.value = formatQuarterLabel(libConfig.calendar.year!, libConfig.calendar.quarter * 3);
      } else if (libConfig.calendar.month === -1) {          // yearly
        contentTitle.value = formatDate(libConfig.calendar.year!, 1, 1, localeMsg.value.format.year);
      } else if (libConfig.calendar.date === -1) {    // monthly
        contentTitle.value = formatDate(libConfig.calendar.year!, libConfig.calendar.month!, 1, localeMsg.value.format.month);
      } else {                                    // daily
        contentTitle.value = formatDate(libConfig.calendar.year!, libConfig.calendar.month!, libConfig.calendar.date!, localeMsg.value.format.date_long);
      }
      const [startDate, endDate] = getCalendarDateRange(libConfig.calendar.year!, libConfig.calendar.month!, libConfig.calendar.date!, libConfig.calendar.quarter);
      getFileList({ startDate, endDate }, requestId);
    }
  } 
  else if(newIndex === SIDEBAR.TAG) {
    if (libConfig.tag.groupId) {
      const groupId = libConfig.tag.groupId;
      getTagGroupName(groupId).then(name => {
        if (requestId !== currentContentRequestId) return;
        if (name) {
          contentTitle.value = name;
          getFileList({ tagGroupId: groupId }, requestId);
        } else {
          contentTitle.value = "";
          showEmptyContent(requestId);
        }
      }).catch(() => { if (requestId === currentContentRequestId) showEmptyContent(requestId); });
    } else if (libConfig.tag.id === null) {
      contentTitle.value = "";
      showEmptyContent(requestId);
    } else {
      getTagName(libConfig.tag.id, true).then(tagName => {
        if (requestId !== currentContentRequestId) return;
        if (tagName) {
          contentTitle.value = tagName;
          getFileList({ tagId: libConfig.tag.id || 0 }, requestId);
        } else {
          contentTitle.value = "";
          showEmptyContent(requestId);
        }
      });
    }
  }
  else if(newIndex === SIDEBAR.PERSON) {
    if (libConfig.person.id === null) {
      contentTitle.value = "";
      showEmptyContent(requestId);
    } else if (isPeopleAllView.value) {
      // Picasa People view: every named person, one continuous list.
      if (!peopleAllSession) startPeopleSession();
      peopleAllSession = true;
      personFaces.controlsRow = true; // sections mix: keep every row the same height
      contentTitle.value = `${localeMsg.value.sidebar.people}`;
      const personId = libConfig.person.id;
      const keepingPlace = pendingRestoreScrollTop.value !== null;
      // The sidebar follows the grid only once the list is in place.
      peopleSyncPausedUntil = Number.POSITIVE_INFINITY;
      getFileList({ peopleAll: true, foldersAll: true, folderSort: FOLDER_VIEW_SORT, personSince: personFaces.sessionSince }, requestId).then(async () => {
        if (requestId !== currentContentRequestId) return;
        if (keepingPlace) {
          await waitForGroupedGridLayout();
          peopleSyncPausedUntil = performance.now() + 500;
        } else if (Number(personId) > 0 && !peopleSectionOf(personId)) {
          // Not one of the People sections (an unnamed Person 31xx picked from the Timeline):
          // show that person's photos alone rather than the top of the first named person.
          peopleSyncPausedUntil = 0;
          contentTitle.value = libConfig.person.name || `${localeMsg.value.sidebar.people}`;
          getFileList({ personId: Number(personId), personSuggestions: personFaces.reviewMode, personIgnored: personFaces.ignoredMode, personSince: personFaces.sessionSince }, requestId);
        } else if (!(await scrollToPersonSection(personId))) {
          peopleSyncPausedUntil = 0;
        }
      }).catch(() => { peopleSyncPausedUntil = 0; });
    } else {
      // A named person's suggestions / ignored list belongs to the People session
      // (back from it keeps the dimmed tiles); an unnamed group starts its own.
      if (!isNamedPersonName(libConfig.person.name)) peopleAllSession = false;
      contentTitle.value = libConfig.person.name || `${localeMsg.value.sidebar.people}`;
      getFileList({ personId: libConfig.person.id, personSuggestions: personFaces.reviewMode, personIgnored: personFaces.ignoredMode, personSince: personFaces.sessionSince }, requestId);
    }
  }
  else if(newIndex === SIDEBAR.LOCATION) {
    if(libConfig.location.admin1 === null) {
      contentTitle.value = "";
      showEmptyContent(requestId);
    } else {
      if(libConfig.location.name) {
        contentTitle.value = `${libConfig.location.admin1} > ${libConfig.location.name}`;
        getFileList({ locationAdmin1: libConfig.location.admin1, locationName: libConfig.location.name }, requestId);
      } else {
        contentTitle.value = `${libConfig.location.admin1}`;
        getFileList({ locationAdmin1: libConfig.location.admin1 }, requestId);
      } 
    }
  }
  else if(newIndex === SIDEBAR.CAMERA) {
    if (!config.camera.isCamera) {
      const lensMake = (libConfig.camera as any).lensMake;
      const lensModel = (libConfig.camera as any).lensModel;
      if (lensMake === null) {
        contentTitle.value = "";
        showEmptyContent(requestId);
      } else if (lensModel) {
        contentTitle.value = `${lensMake} > ${lensModel}`;
        getFileList({ lensMake, lensModel }, requestId);
      } else {
        contentTitle.value = `${lensMake}`;
        getFileList({ lensMake }, requestId);
      }
    } else if(libConfig.camera.make === null) {
      contentTitle.value = "";
      showEmptyContent(requestId);
    } else {
      if(libConfig.camera.model) {
        contentTitle.value = `${libConfig.camera.make} > ${libConfig.camera.model}`;
        getFileList({ make: libConfig.camera.make, model: libConfig.camera.model }, requestId);
      } else {
        contentTitle.value = `${libConfig.camera.make}`;
        getFileList({ make: libConfig.camera.make }, requestId);
      } 
    }
  } 

  if(fileList.value.length === 0) {
    isLoading.value = false;
  }
}

// --- Similar Search Mode Logic ---
function enterSimilarSearchMode(file: any) {
  if (!PHOTO_DISCOVERY_ENABLED) return;
  if (file.file_type !== 1 && file.file_type !== 3) {
    return;
  }

  // Increment request ID to cancel any previous thumbnail generation and reset queue
  currentThumbRequestId++;
  // 1. Backup current state
  if (tempViewMode.value === 'none') {
    backupState.value = createViewBackup();
  }

  // 2. Set mode
  tempViewMode.value = 'similar';
  showQuickView.value = false;
  
  // 3. Update Title to indicate context
  contentTitle.value = localeMsg.value.search.similar_images + ' - ' + file.name;

  // 4. Perform Search (reusing existing API call logic)
  const requestId = ++currentContentRequestId;
  showLoadingContent(requestId);
  
  // Reset scroll and selection
  scrollPosition.value = 0;
  selectedItemIndex.value = 0;
  if (gridViewRef.value) {
    gridViewRef.value.scrollToPosition(0);
  }
  
  getImageSearchFileList("", file.id, requestId);
}

// --- Person Search Mode Logic ---
async function enterPersonSearchMode(file: any) {
  if (!file || !file.id) {
    return;
  }

  // fetch faces
  const faces = await getFacesForFile(file.id);
  if (!faces || faces.length === 0) {
     toast.info(localeMsg.value.tooltip.not_found.recognized_person || "No recognized person found");
     return;
  }

  // Find first face with person_id
  const face = faces.find((f: any) => f.person_id && f.person_id > 0);
  if (!face) {
     toast.info(localeMsg.value.tooltip.not_found.recognized_person || "No recognized person found");
     return;
  }

  await enterPersonTempView(Number(face.person_id), face.person_name || '');
}

// Open a temporary view of all photos of a specific person. Used by both
// "find this person" and clicking a person name in the file info panel.
async function enterPersonTempView(personId: number, personName: string) {
  if (!personId || personId <= 0) return;

  // Increment request ID to cancel any previous thumbnail generation and reset queue
  currentThumbRequestId++;
  // 1. Backup current state
  if (tempViewMode.value === 'none') {
    backupState.value = createViewBackup();
  }

  // 2. Set mode
  tempViewMode.value = 'person';
  showQuickView.value = false;

  // 3. Update libConfig.person to reflect the selected person
  suppressPersonContextRefresh = true;
  libConfig.person.id = personId;
  libConfig.person.name = personName || null;
  await nextTick();
  suppressPersonContextRefresh = false;

  // 4. Update Title to indicate context
  contentTitle.value = personName || localeMsg.value.sidebar.people;

  // 5. Perform Search
  const requestId = ++currentContentRequestId;
  showLoadingContent(requestId);

  // Reset scroll and selection
  scrollPosition.value = 0;
  selectedItemIndex.value = 0;
  if (gridViewRef.value) {
    gridViewRef.value.scrollToPosition(0);
  }

  getFileList({ personId, personSuggestions: personFaces.reviewMode, personIgnored: personFaces.ignoredMode, personSince: personFaces.sessionSince, searchFileType: 0 }, requestId);
}

// Click a person name in the file info panel → "find this person".
function handleNavigatePerson(payload: { personId: number; personName: string }) {
  void enterPersonTempView(Number(payload?.personId || 0), payload?.personName || '');
}

function openPhotoFolder(file: any) {
  if (!file?.album_id || !file.file_path) return;
  pendingFocusedFileId = file.id;
  enterAlbumPreviewMode(file);
  void restoreFocusedFileAfterListRefresh();
}

function enterAlbumPreviewMode(file: any, targetFolderPath?: string) {
  if (!file.album_id) return;
  const folderPath = targetFolderPath || getFolderPath(file.file_path);
  if (!folderPath) return;
  if (tempViewMode.value === 'album' && currentQueryParams.value.searchFolder === folderPath) return;

  // 1. Backup current state
  if (tempViewMode.value === 'none') {
    backupState.value = createViewBackup();
  }
  
  // Increment request ID to cancel any previous thumbnail generation and reset queue
  currentThumbRequestId++;
  // 2. Set mode
  tempViewMode.value = 'album';
  showQuickView.value = false;
  
  // 3. Update Title and Fetch Files
  getAlbum(file.album_id).then((album: any) => {
    if (album) {
      if(folderPath === album.path) { // current folder is root
        contentTitle.value = album.name;
      } else {
        contentTitle.value = formatFolderBreadcrumb(folderPath || "", album.path);
      };
    }
  });

  // 4. Fetch Files
  const requestId = ++currentContentRequestId;
  
  // Reset list for loading state
  clearContentRows();
  totalFileCount.value = 0;
  totalFileSize.value = 0;
  
  // Reset scroll and selection
  scrollPosition.value = 0;
  selectedItemIndex.value = 0;
  if (gridViewRef.value) {
    gridViewRef.value.scrollToPosition(0);
  }
  
  getFileList({ searchFolder: folderPath }, requestId);
}

function exitTempViewMode() {
  if (!backupState.value) return;

  const state = backupState.value;
  
  // 1. Restore State
  clearSelectionForFileListUpdate();
  for (const file of state.fileList) {
    if (file) file.isSelected = false;
  }
  fileList.value = state.fileList;
  groupedModeActive.value = Boolean(state.groupedModeActive);
  groupedRows.value = state.groupedRows || [];
  totalRowCount.value = Number(state.totalRowCount || 0);
  groupedTimelineGroups.value = state.groupedTimelineGroups || [];
  folderGroupRoots.value = state.folderGroupRoots || [];
  groupMetaMap.clear();
  for (const [groupId, meta] of state.groupMetaEntries || []) {
    groupMetaMap.set(groupId, meta);
  }
  fileIdToGroupId.clear();
  for (const [fileId, groupId] of state.fileIdToGroupIdEntries || []) {
    fileIdToGroupId.set(fileId, groupId);
  }
  groupSelectedCountMap.value = {};
  groupSelectedSizeMap.value = {};
  totalFileCount.value = state.totalFileCount;
  totalFileSize.value = state.totalFileSize;
  contentTitle.value = state.contentTitle;
  selectedItemIndex.value = state.selectedItemIndex;
  scrollPosition.value = state.scrollPosition;
  timelineData.value = state.timelineData;
  currentQueryParams.value = state.currentQueryParams;
  currentQuerySource.value = state.currentQuerySource || 'query';
  currentSmartQueryParams.value = state.currentSmartQueryParams || null;
  currentCollectionId.value = state.currentCollectionId || null;
  currentSearchFileIds.value = [...(state.currentSearchFileIds || [])];
  // Increment request ID to cancel any previous thumbnail generation (from temp view)
  currentThumbRequestId++;

  // 2. Reset Mode
  tempViewMode.value = 'none';
  showQuickView.value = false;
  backupState.value = null;

  // 3. Restore Scroll Position (need to wait for Vue to re-render the list)
  // Using nextTick or a small timeout
  setTimeout(() => {
    if (gridViewRef.value) {
      gridViewRef.value.scrollToPosition(state.scrollTop);
    }
  }, 0);
  
  // 4. Ensure the originally selected item is highlighted/visible logic is handled by the restored index
  updateSelectedImage(selectedItemIndex.value);
}

function handleTitleClick() {
  switch (tempViewMode.value) {
    case 'similar':
    case 'camera':
    case 'lens':
    case 'location':
      exitTempViewMode();
      break;
    case 'person':
      config.main.sidebarIndex = SIDEBAR.PERSON;
      break;
    case 'album':
      config.main.sidebarIndex = SIDEBAR.ALBUM;

      // Get first file to extract album info
      const file = fileList.value[0];
      if (!file || !file.album_id || !file.folder_id) return;
      
      const folderPath = getFolderPath(file.file_path);
      
      // Set libConfig.album to select this folder in Album tab
      libConfig.album.id = file.album_id;
      libConfig.album.folderId = file.folder_id;
      libConfig.album.folderPath = folderPath;
      libConfig.album.selected = false;
      
      // Emit event to trigger album expansion in AlbumList
      tauriEmit('expand-album-folder', { albumId: file.album_id, folderPath: folderPath });
      break;
    default:
      break;
  }

  exitTempViewMode();
}

// update file state after a save from either FileInfo or EditImage
const onFileSaved = async (success: boolean, payload: SavedFilePayload = {}) => {
  if (success) {
    if (payload.saveAsNew && payload.filePath) {
      uiStore.updateFileVersion(payload.filePath);
      clearPreviewPreloadCache(payload.filePath);
      const inserted = await indexAndInsertSavedFile(payload.filePath, payload.saveAsContext || null);
      if (!inserted) {
        await updateContent();
      } else {
        getCurrentQueryTimeLine().then(data => {
          timelineData.value = data;
        });
      }
      toast.success(localeMsg.value.tooltip.save_image.save_as_success || localeMsg.value.tooltip.save_image.success);
    } else {
      const savedFile = fileList.value[selectedItemIndex.value];
      if (savedFile?.file_path) {
        uiStore.updateFileVersion(savedFile.file_path);
        clearPreviewPreloadCache(savedFile.file_path);
      }
      if (savedFile && Number(savedFile.rotate || 0) !== 0) {
        savedFile.rotate = 0;
        await setFileRotate(savedFile.id, 0);
        await syncFileMetaToImageViewer(savedFile.id, { rotate: 0 });
      }
      await updateFile(fileList.value[selectedItemIndex.value]);
      toast.success(localeMsg.value.tooltip.save_image.success);
    }
  } else {
    toast.error(localeMsg.value.tooltip.save_image.failed);
  }
}

const getClipboardFilePaths = (files: any[], limit = 10) => {
  const paths: string[] = [];
  const seenPaths = new Set<string>();

  for (const file of files) {
    const primaryPath = String(file?.file_path || '');
    if (!primaryPath) continue;

    const groupPaths = [primaryPath];
    if (file?.media_subtype === 'raw_jpeg_pair') {
      const companionPath = String(file.live_photo_video_path || '');
      if (companionPath) groupPaths.push(companionPath);
    }

    const uniqueGroupPaths = groupPaths.filter(path => !seenPaths.has(path));
    if (paths.length + uniqueGroupPaths.length > limit) continue;
    for (const path of uniqueGroupPaths) {
      seenPaths.add(path);
      paths.push(path);
    }
  }

  return paths;
};

const clickCopyImages = async (fallbackFile?: any) => {
  if (isProcessing.value) return;

  let copiedCount = 0;
  let requestedCount = 0;
  let cancelled = false;
  let filePaths: string[] = [];
  try {
    if (selectMode.value && selectedCount.value > 0) {
      requestedCount = selectedCount.value;
      const selectedItems = await getSelectedItemsForClipboard(10);
      if (!selectedItems) {
        cancelled = true;
        return;
      }
      filePaths = getClipboardFilePaths(selectedItems, 20);
    } else if (fallbackFile) {
      filePaths = getClipboardFilePaths([fallbackFile]);
      requestedCount = filePaths.length;
    }
    if (filePaths.length === 0) {
      cancelled = true;
      return;
    }
    isProcessing.value = true;
    copiedCount = Number(await copyImages(filePaths)) || 0;
  } finally {
    isProcessing.value = false;
    if (cancelled) {
      return;
    } else if (copiedCount > 0) {
      toast.success(t('tooltip.copy_image.success', { count: copiedCount.toLocaleString() }));
      if (requestedCount > 10) {
        toast.warning(t('tooltip.copy_image.limit', { count: 10 }));
      }
    } else {
      toast.error(localeMsg.value.tooltip.copy_image.failed);
    }
  }
}

const appPathForMediaKind = (kind: 'image' | 'video') =>
  String(config.defaultExternalApp(kind)?.path || '');

const EXTERNAL_OPEN_WARNING_THRESHOLD = 100;

const launchInExternalApp = async (paths: string[], appPath: string) => {
  try {
    await openFilesWithApp(paths, appPath);
  } catch (error) {
    console.error('Failed to open external app:', error);
    toast.error(t('tooltip.open_external.failed'));
  }
};

const confirmExternalOpen = () => {
  const pending = pendingExternalOpen.value;
  showExternalOpenWarningMsgbox.value = false;
  pendingExternalOpen.value = null;
  if (pending) void launchInExternalApp(pending.paths, pending.appPath);
};

const cancelExternalOpen = () => {
  showExternalOpenWarningMsgbox.value = false;
  pendingExternalOpen.value = null;
};

const openInExternalApp = async (appId?: string) => {
  const items = selectMode.value
    ? (selectedCount.value > 0 ? await getActionableSelectedItemsForAction() : [])
    : [fileList.value[selectedItemIndex.value]].filter(Boolean);
  if (!items || items.length === 0) return;

  const kind = getMediaKind(items);
  if (kind === 'empty') return;
  if (kind === 'mixed') {
    toast.warning(t('tooltip.open_external.mixed_selection'));
    return;
  }

  const appPath = appId
    ? String(config.externalAppsFor(kind).find((app: any) => app.id === appId)?.path || '')
    : appPathForMediaKind(kind);
  if (!appPath) {
    toast.warning(t('tooltip.open_external.no_app'));
    return;
  }

  const paths = items.map((item: any) => item.file_path).filter(Boolean);
  if (paths.length === 0) return;

  if (paths.length > EXTERNAL_OPEN_WARNING_THRESHOLD) {
    pendingExternalOpen.value = { paths, appPath };
    showExternalOpenWarningMsgbox.value = true;
    return;
  }

  await launchInExternalApp(paths, appPath);
}

// Send to > Email and the status bar's Email button (LAP-008): the selection (off-screen selected
// photos included) or the current photo, attached as shown (edits rendered) in the default email app's review dialog.
let emailDraftBusy = false;
const sendSelectedByEmail = async () => {
  if (emailDraftBusy) return;
  const items = selectMode.value
    ? (selectedCount.value > 0 ? await getActionableSelectedItemsForAction() : [])
    : [fileList.value[selectedItemIndex.value]].filter(Boolean);
  const ids = (items || []).filter((item: any) => isRealFileItem(item) && item.file_path).map((item: any) => Number(item.id));
  if (ids.length === 0) {
    toast.warning('Select one or more photos to email.');
    return;
  }
  emailDraftBusy = true;
  try {
    const opened = await emailFilesDraft(ids);
    if (opened) toast.success('Photos opened in your email app.');
  } catch (error) {
    toast.error(`Could not prepare the email draft: ${error}`);
  } finally {
    emailDraftBusy = false;
  }
}

// Picasa's Tools > Adjust Date and Time (LAP-049): the photo in focus (or the first selected one) is
// the anchor whose new date the user types; every selected photo moves by the same amount.
const adjustDate = ref<{ ids: number[]; anchorId: number; anchorName: string; anchorDate: number } | null>(null);
const takenSeconds = (file: any) => Number(file?.taken_date || 0) || Number(file?.created_at || 0);
const openAdjustDate = async () => {
  const items = selectMode.value
    ? (selectedCount.value > 0 ? await getActionableSelectedItemsForAction() : [])
    : [fileList.value[selectedItemIndex.value]].filter(Boolean);
  const files = (items || []).filter((item: any) => isRealFileItem(item));
  const focused = fileList.value[selectedItemIndex.value];
  const anchor = files.find((f: any) => Number(f.id) === Number(focused?.id)) || files.find((f: any) => takenSeconds(f) > 0);
  if (!anchor || !takenSeconds(anchor)) {
    toast.warning('Select one or more photos with a date to adjust.');
    return;
  }
  adjustDate.value = { ids: files.map((f: any) => Number(f.id)), anchorId: Number(anchor.id), anchorName: anchor.name, anchorDate: takenSeconds(anchor) };
};
const applyAdjustDate = async (newTakenDate: number) => {
  const job = adjustDate.value;
  adjustDate.value = null;
  if (!job) return;
  try {
    const changed = await adjustFilesTakenDate(job.ids, job.anchorId, newTakenDate);
    const delta = newTakenDate - job.anchorDate;
    const ids = new Set(job.ids);
    for (const item of fileList.value) {     // loaded rows show the new date at once
      if (item && ids.has(Number(item.id)) && takenSeconds(item)) item.taken_date = takenSeconds(item) + delta;
    }
    toast.success(`Adjusted the date and time of ${changed.toLocaleString()} photo${changed === 1 ? '' : 's'}.`);
    if (nativeGridOn.value) void nativeGridRefresh();
    if (gridViewRef.value) pendingRestoreScrollTop.value = gridViewRef.value.getScrollTop();
    if ((isPeopleAllView.value && isPeopleAllLoaded()) || (isFoldersAllView.value && isFoldersAllLoaded())) pendingKeepPeopleRows = true;
    pendingInitialSelectedIndex = selectedItemIndex.value;
    hasRestoredInitialSelection = false;
    void updateContent(true);                // date sorting and grouping follow the new dates
  } catch (error) {
    toast.error(`Could not adjust the date: ${error}`);
  }
};

// Picasa's Geotag / Clear Geotags (LAP-049): the selection, or the photo in focus.
const geotag = ref<{ ids: number[]; latitude: number | null; longitude: number | null; placeName: string } | null>(null);
const geotagTargets = async () => {
  const items = selectMode.value
    ? (selectedCount.value > 0 ? await getActionableSelectedItemsForAction() : [])
    : [fileList.value[selectedItemIndex.value]].filter(Boolean);
  return (items || []).filter((item: any) => isRealFileItem(item));
};
const applyLocationToRows = (ids: Set<number>, latitude: number | null, longitude: number | null, name: string | null) => {
  for (const item of fileList.value) {
    if (item && ids.has(Number(item.id))) {
      Object.assign(item, { gps_latitude: latitude, gps_longitude: longitude, gps_altitude: null, geo_name: name, geo_admin1: null, geo_admin2: null, geo_cc: null });
    }
  }
};
const openGeotag = async () => {
  const files = await geotagTargets();
  if (!files.length) { toast.warning('Select one or more photos to place.'); return; }
  const placed = files.find((f: any) => f.gps_latitude != null && f.gps_longitude != null);
  geotag.value = { ids: files.map((f: any) => Number(f.id)), latitude: placed?.gps_latitude ?? null, longitude: placed?.gps_longitude ?? null, placeName: placed?.geo_name || '' };
};
const applyGeotag = async (place: { latitude: number; longitude: number; name: string | null }) => {
  const job = geotag.value;
  geotag.value = null;
  if (!job) return;
  try {
    const changed = await setFilesLocation(job.ids, place.latitude, place.longitude, place.name);
    applyLocationToRows(new Set(job.ids), place.latitude, place.longitude, place.name);
    toast.success(`Placed ${changed.toLocaleString()} photo${changed === 1 ? '' : 's'}${place.name ? ` at ${place.name}` : ''}.`);
  } catch (error) {
    toast.error(`Could not set the place: ${error}`);
  }
};
const clearGeotags = async () => {
  const files = await geotagTargets();
  if (!files.length) return;
  try {
    const ids = files.map((f: any) => Number(f.id));
    const changed = await setFilesLocation(ids, null, null, null);
    applyLocationToRows(new Set(ids), null, null, null);
    toast.success(`Cleared the geotags of ${changed.toLocaleString()} photo${changed === 1 ? '' : 's'}.`);
  } catch (error) {
    toast.error(`Could not clear the geotags: ${error}`);
  }
};

// Picasa's Create Picture Collage (LAP-049): the selected photos, or else the photos of the focused
// photo's folder that are loaded, in their order.
const collage = ref<{ ids: number[] } | null>(null);
const isPhotoItem = (item: any) => isRealFileItem(item) && (item.file_type === 1 || item.file_type === 3);
const openCollage = async () => {
  let files: any[];
  if (selectMode.value && selectedCount.value > 0) {
    files = ((await getActionableSelectedItemsForAction()) || []).filter(isPhotoItem);
  } else {
    const focused = fileList.value[selectedItemIndex.value];
    const folderOf = (item: any) => String(item?.file_path || '').replace(/[\\/][^\\/]*$/, '');
    const folder = folderOf(focused);
    files = folder ? fileList.value.filter((item: any) => isPhotoItem(item) && folderOf(item) === folder) : [];
    if (!files.length && isPhotoItem(focused)) files = [focused];
  }
  const seen = new Set<number>();
  const ids = files.map((f: any) => Number(f.id)).filter((id) => id > 0 && !seen.has(id) && seen.add(id));
  if (!ids.length) { toast.warning('Select one or more photos for the collage.'); return; }
  collage.value = { ids };
};
const applyCollage = async (opts: { layout: string; width: number; height: number; spacing: number; bgColor: string; includeCaptions: boolean }) => {
  const job = collage.value;
  collage.value = null;
  if (!job) return;
  try {
    const path = await createPictureCollage(job.ids.slice(0, 200), opts.layout, opts.width, opts.height, opts.spacing, opts.bgColor, opts.includeCaptions);
    toast.success(`Created ${String(path).split(/[\\/]/).pop()} next to the photos.`);
    if (nativeGridOn.value) void nativeGridRefresh();
    if (gridViewRef.value) pendingRestoreScrollTop.value = gridViewRef.value.getScrollTop();
    if ((isPeopleAllView.value && isPeopleAllLoaded()) || (isFoldersAllView.value && isFoldersAllLoaded())) pendingKeepPeopleRows = true;
    pendingInitialSelectedIndex = selectedItemIndex.value;
    hasRestoredInitialSelection = false;
    void updateContent(true);
  } catch (error) {
    toast.error(`Could not create the collage: ${error}`);
  }
};

// Picasa's File > Export Picture to Folder (LAP-049): the selected photos, or the photo in focus,
// into Pictures\LapCasa\Exports\<the first photo's folder name> unless another folder is chosen.
const exportJob = ref<{ ids: number[]; defaultFolder: string } | null>(null);
const openExportToFolder = async () => {
  const items = selectMode.value
    ? (selectedCount.value > 0 ? await getActionableSelectedItemsForAction() : [])
    : [fileList.value[selectedItemIndex.value]].filter(Boolean);
  const files = (items || []).filter(isPhotoItem);
  if (!files.length) { toast.warning('Select one or more photos to export.'); return; }
  const folderName = String(files[0].file_path || '').split(/[\\/]/).slice(-2, -1)[0] || 'Export';
  let defaultFolder = '';
  try { defaultFolder = await joinPath(await pictureDir(), 'LapCasa', 'Exports', folderName); } catch { /* the owner picks one */ }
  exportJob.value = { ids: files.map((f: any) => Number(f.id)), defaultFolder };
};
const applyExportToFolder = async (opts: { destFolder: string; maxDimension: number | null; quality: number }) => {
  const job = exportJob.value;
  exportJob.value = null;
  if (!job) return;
  toast.info(`Exporting ${job.ids.length.toLocaleString()} photo${job.ids.length === 1 ? '' : 's'}...`);
  try {
    const paths = await exportPicturesToFolder(job.ids, opts.destFolder, opts.maxDimension, opts.quality);
    toast.success(`Exported ${paths.length.toLocaleString()} photo${paths.length === 1 ? '' : 's'} to ${opts.destFolder}.`);
  } catch (error) {
    toast.error(`Could not export: ${error}`);
  }
};

// Picasa's Tools > Make a Poster (LAP-049): the one selected photo, or the photo in focus.
const poster = ref<{ id: number; name: string } | null>(null);
const openPoster = async () => {
  const items = selectMode.value && selectedCount.value > 0
    ? ((await getActionableSelectedItemsForAction()) || [])
    : [fileList.value[selectedItemIndex.value]].filter(Boolean);
  const photos = items.filter(isPhotoItem);
  if (photos.length !== 1) { toast.warning('Select one photo for the poster.'); return; }
  poster.value = { id: Number(photos[0].id), name: String(photos[0].name || '') };
};
const applyPoster = async (opts: { cols: number; rows: number; overlapPx: number }) => {
  const job = poster.value;
  poster.value = null;
  if (!job) return;
  toast.info(`Making a ${opts.cols} x ${opts.rows} poster...`);
  try {
    const sheets = await createPosterTiles(job.id, opts.cols, opts.rows, opts.overlapPx);
    const folder = String(sheets[0] || '').split(/[\\/]/).slice(-2, -1)[0] || '';
    toast.success(`Made a ${opts.cols} x ${opts.rows} poster: ${sheets.length} sheets in ${folder}, next to the photo.`);
  } catch (error) {
    toast.error(`Could not make the poster: ${error}`);
  }
};

const onRenameFile = async (newName: string) => {
  if(selectedItemIndex.value >= 0) {
    const file = fileList.value[selectedItemIndex.value];
    const fileName = combineFileName(newName, renamingFileName.value.ext ?? '');
    if (fileName === file.name) {
      showRenameMsgbox.value = false;
      return;
    }
    const newFilePath = await renameFile(file.id, file.file_path, fileName );
    if(newFilePath) {
      console.log('onRenameFile:', newFilePath);
      file.name = fileName;
      file.file_path = newFilePath;
      showRenameMsgbox.value = false;
      errorMessage.value = '';
    } else {
      errorMessage.value = localeMsg.value.msgbox.rename_file.error;
    }
  }
}

const refreshAffectedAlbums = async (albumIds: Array<number | null | undefined>) => {
  const uniqueAlbumIds = Array.from(
    new Set(
      albumIds
        .map((id) => Number(id || 0))
        .filter((id) => id > 0),
    ),
  );

  if (uniqueAlbumIds.length === 0) return;

  const albums = (
    await Promise.all(uniqueAlbumIds.map((albumId) => recountAlbum(albumId)))
  ).filter(Boolean);

  if (albums.length > 0) {
    await tauriEmit('albums-refreshed', { albums, refreshFolders: false });
  }
};

const refreshLibraryTotalCount = async () => {
  await tauriEmit('library-total-refreshed', { source: 'content' });
};

function rebuildSelectionAfterListMutation(selectedIds: Set<number>) {
  let remainingCount = 0;
  let remainingSize = 0;
  selectedFileIds.clear();
  for (const file of fileList.value) {
    const selected = isRealFileItem(file) && selectedIds.has(Number(file.id));
    file.isSelected = selected;
    if (selected) {
      selectedFileIds.add(Number(file.id));
      remainingCount++;
      remainingSize += Number(file.size || 0);
    }
  }
  recomputeLoadedGroupSelectedCounts();
  selectedCount.value = remainingCount;
  selectedSize.value = remainingCount === totalFileCount.value ? totalFileSize.value : remainingSize;
  syncSelectionVersions();

  if (remainingCount === 0) {
    selectMode.value = false;
    lastSelectedIndex.value = -1;
    keyboardSelectionAnchorIndex.value = -1;
  }
}

const onMoveTo = async () => {
  const affectedAlbumIds = new Set<number>();
  const destPath = String(libConfig.destFolder.folderPath || '');
  const destAlbumId = Number(libConfig.destFolder.albumId || 0);
  const destLabel = getFolderName(destPath) || destPath;
  let successCount = 0;

  // Resolve destination folder ID: when the user selects an album root (not a
  // subfolder), destFolder.folderId is null. Ensure the root folder record
  // exists in afolders so that moved files keep a valid folder_id.
  let destFolderId = Number(libConfig.destFolder.folderId || 0);
  if (destFolderId <= 0 && destPath) {
    if (destAlbumId > 0) {
      const resolved = await selectFolder(destAlbumId, destPath);
      if (resolved?.id) {
        destFolderId = resolved.id;
      }
    }
  }

  if (selectMode.value && selectedCount.value > 0) {    // multi-select mode
    const sourceLabel = t('toolbar.filter.select_count', { count: selectedCount.value.toLocaleString() });
    const items = await getActionableSelectedItemsForAction();
    if (!items) return;
    if (!await confirmLargeBatch(items.length)) return;
    const moves = await runWithKeyedConcurrency(
      items,
      item => getTransferDestinationKey(item),
      async item => {
        const movedFile = await moveFile(item.id, item.file_path, destFolderId, destPath);
        return { item, movedFile };
      },
    );
    const successfulMoves = moves.flatMap(result =>
      result.status === 'fulfilled' && result.value.movedFile ? [result.value] : [],
    );
    const successIds = successfulMoves.map(({ item }) => item.id);
    successfulMoves.forEach(({ item, movedFile }) => {
      console.log('onMoveTo:', movedFile);
      affectedAlbumIds.add(Number(item.album_id || 0));
    });
    const failedCount = moves.filter(
      result => result.status === 'rejected' || !result.value.movedFile,
    ).length;
    if (successIds.length > 0) {
      successCount = successIds.length;
      const successIdSet = new Set(successIds);
      const remainingSelectedIds = new Set(
        items
          .filter(item => !successIdSet.has(item.id))
          .map(item => Number(item.id)),
      );
      fileList.value = fileList.value.filter((f) => !successIdSet.has(f.id));
      totalFileCount.value = fileList.value.length;
      totalFileSize.value = fileList.value.reduce((total, file) => total + file.size, 0);
      selectedItemIndex.value = fileList.value.length > 0 ? Math.min(selectedItemIndex.value, fileList.value.length - 1) : -1;
      rebuildSelectionAfterListMutation(remainingSelectedIds);
      toast.success(t('msgbox.move_to.success', { source: sourceLabel, dest: destLabel }));
    }
    if (failedCount > 0 && successCount > 0) {
      toast.error(t('msgbox.move_to.error', { source: sourceLabel, dest: destLabel }));
    }
  } 
  else if(selectedItemIndex.value >= 0) {               // single select mode
    const file = fileList.value[selectedItemIndex.value];
    const sourceLabel = file.name;
    const movedFile = await moveFile(file.id, file.file_path, destFolderId, destPath);
    if(movedFile) {
      console.log('onMoveTo:', movedFile);
      affectedAlbumIds.add(Number(file.album_id || 0));
      removeFromFileList(selectedItemIndex.value);
      successCount = 1;
      toast.success(t('msgbox.move_to.success', { source: sourceLabel, dest: destLabel }));
    }
  }

  if (destAlbumId > 0) affectedAlbumIds.add(destAlbumId);
  await refreshAffectedAlbums(Array.from(affectedAlbumIds));
  await refreshLibraryTotalCount();
  if (successCount > 0 && (groupedModeActive.value || effectiveGroupBy.value > 0)) {
    await updateContent(true);
  }

  if (successCount === 0) {
    const sourceLabel = selectMode.value
      ? t('toolbar.filter.select_count', { count: selectedCount.value.toLocaleString() })
      : (fileList.value[selectedItemIndex.value]?.name || '');
    toast.error(t('msgbox.move_to.error', { source: sourceLabel, dest: destLabel }));
  }

  showMoveTo.value = false;
}

const selectSystemDestination = async (title: string) => {
  const destination = await openDialog({
    title,
    multiple: false,
    directory: true,
  });
  return !destination || Array.isArray(destination) ? null : String(destination);
}

const requestFileConflict = (
  name: string,
  destination: string,
  showApplyAll: boolean,
  allowReplace = true,
): Promise<{ policy: FileConflictPolicy; applyAll: boolean }> => {
  fileConflictDialog.value = { show: true, name, destination, showApplyAll, allowReplace };
  return new Promise(resolve => {
    fileConflictResolver = resolve;
  });
}

const resolveFileConflict = (result: { policy: FileConflictPolicy; applyAll: boolean }) => {
  fileConflictDialog.value.show = false;
  fileConflictResolver?.(result);
  fileConflictResolver = null;
}

const resolveConflictPolicy = async (
  sourcePath: string,
  name: string,
  destPath: string,
  applyAllPolicy: FileConflictPolicy | null,
  showApplyAll: boolean,
  sameDestinationMeansSkip: boolean,
) => {
  const destinationPath = getFullPath(destPath, name);
  const isSamePath =
    normalizePathForCompare(sourcePath) === normalizePathForCompare(destinationPath);
  if (isSamePath && sameDestinationMeansSkip) {
    toast.info(t('msgbox.file_conflict.same_folder'));
    return { policy: 'skip' as FileConflictPolicy, applyAll: false };
  }
  if (!await checkFileExists(destinationPath)) {
    return { policy: 'keep_both' as FileConflictPolicy, applyAll: false };
  }
  if (applyAllPolicy && !(isSamePath && applyAllPolicy === 'replace')) {
    return { policy: applyAllPolicy, applyAll: true };
  }
  return requestFileConflict(name, destPath, showApplyAll, !isSamePath);
}

const getFilesForFolderAction = async () => {
  if (selectMode.value) {
    return selectedCount.value > 0 ? await getActionableSelectedItemsForAction() : [];
  }
  return selectedItemIndex.value >= 0 ? [fileList.value[selectedItemIndex.value]] : [];
}

const getTransferDestinationKey = (file: any) =>
  String(file?.name || getFolderName(file?.file_path || '')).normalize('NFC').toLowerCase();

const resolveLibraryDestination = async (destPath: string) => {
  const albums = await getAllAlbums();
  const album = Array.isArray(albums)
    ? albums.find(item => isWithinRootPath(destPath, item.path))
    : null;
  if (!album) return null;

  const folder = await selectFolder(album.id, destPath);
  return folder?.id ? { albumId: Number(album.id), folderId: Number(folder.id) } : null;
}

const onMoveToFolder = async () => {
  const files = await getFilesForFolderAction();
  if (!files || files.length === 0) return;

  const destPath = await selectSystemDestination(t('msgbox.move_to_folder.title'));
  if (!destPath) return;
  if (!await confirmLargeBatch(files.length)) return;

  const sourceLabel = selectMode.value
    ? t('toolbar.filter.select_count', { count: files.length.toLocaleString() })
    : (files[0]?.name || '');
  const libraryDestination = await resolveLibraryDestination(destPath);
  if (!libraryDestination) {
    const confirmed = await ask(
      t('msgbox.move_to_folder.warning', { source: sourceLabel, dest: destPath }),
      {
        title: t('msgbox.move_to_folder.confirm_title'),
        kind: 'warning',
        okLabel: t('msgbox.move_to_folder.ok'),
        cancelLabel: t('msgbox.cancel'),
      },
    );
    if (!confirmed) return;
  }

  const affectedAlbumIds = new Set<number>();
  let applyAllPolicy: FileConflictPolicy | null = null;
  const operations: Array<{ file: any; policy: FileConflictPolicy }> = [];
  for (const file of files) {
    if (!file?.file_path) continue;
    const conflict = await resolveConflictPolicy(
      file.file_path,
      file.name,
      destPath,
      applyAllPolicy,
      files.length > 1,
      true,
    );
    if (conflict.applyAll) applyAllPolicy = conflict.policy;
    if (conflict.policy === 'skip') continue;
    operations.push({ file, policy: conflict.policy });
  }
  const moveResults = await runWithKeyedConcurrency(
    operations,
    ({ file }) => getTransferDestinationKey(file),
    async ({ file, policy }) => {
      const movedFile = libraryDestination
        ? await moveFile(file.id, file.file_path, libraryDestination.folderId, destPath, policy)
        : await moveFileOutsideLibrary(file.id, file.file_path, destPath, policy);
      if (!movedFile) throw new Error(`Failed to move ${file.file_path}`);
      return { file, movedFile };
    },
  );
  const successfulMoves = moveResults.flatMap(result =>
    result.status === 'fulfilled' ? [result.value] : [],
  );
  const successIds = successfulMoves.map(({ file }) => file.id);
  successfulMoves.forEach(({ file }) => {
    affectedAlbumIds.add(Number(file.album_id || 0));
  });
  if (libraryDestination && successfulMoves.length > 0) {
    affectedAlbumIds.add(libraryDestination.albumId);
  }

  if (successIds.length > 0) {
    const successIdSet = new Set(successIds);
    const remainingSelectedIds = new Set(
      files
        .filter(file => !successIdSet.has(file.id))
        .map(file => Number(file.id)),
    );
    fileList.value = fileList.value.filter(file => !successIdSet.has(file.id));
    totalFileCount.value = fileList.value.length;
    totalFileSize.value = fileList.value.reduce((total, file) => total + file.size, 0);
    selectedItemIndex.value = fileList.value.length > 0
      ? Math.min(selectedItemIndex.value, fileList.value.length - 1)
      : -1;
    rebuildSelectionAfterListMutation(remainingSelectedIds);
    toast.success(t('msgbox.move_to_folder.success', { source: sourceLabel, dest: getFolderName(destPath) || destPath }));
    await refreshAffectedAlbums(Array.from(affectedAlbumIds));
    await refreshLibraryTotalCount();
    // Moving a file changes its grouping key (for example, folder grouping).
    // The flat list was updated optimistically above, but grouped rows and
    // group counts must be rebuilt from the current query result.
    if (groupedModeActive.value || effectiveGroupBy.value > 0) {
      await updateContent(true);
    }
  }
  if (moveResults.some(result => result.status === 'rejected')) {
    toast.error(t('msgbox.move_to_folder.error', { source: sourceLabel, dest: getFolderName(destPath) || destPath }));
  }
}

const onCopyToFolder = async () => {
  const destPath = await selectSystemDestination(t('msgbox.copy_to_folder.title'));
  if (!destPath) return;

  const files = await getFilesForFolderAction();
  if (!files || files.length === 0) return;
  if (!await confirmLargeBatch(files.length)) return;

  const libraryDestination = await resolveLibraryDestination(destPath);
  const destLabel = getFolderName(destPath) || destPath;
  const sourceLabel = selectMode.value
    ? t('toolbar.filter.select_count', { count: files.length.toLocaleString() })
    : (files[0]?.name || '');
  let applyAllPolicy: FileConflictPolicy | null = null;
  const operations: Array<{ file: any; policy: FileConflictPolicy }> = [];

  for (const file of files) {
    if (!file?.file_path) continue;
    const conflict = await resolveConflictPolicy(
      file.file_path,
      file.name,
      destPath,
      applyAllPolicy,
      files.length > 1,
      false,
    );
    if (conflict.applyAll) applyAllPolicy = conflict.policy;
    if (conflict.policy === 'skip') continue;
    operations.push({ file, policy: conflict.policy });
  }
  const copyResults = await runWithKeyedConcurrency(
    operations,
    ({ file }) => getTransferDestinationKey(file),
    async ({ file, policy }) => {
      const copiedFile = await copyFile(file.file_path, destPath, policy);
      if (!copiedFile) throw new Error(`Failed to copy ${file.file_path}`);
      if (libraryDestination) {
        const indexedFile = await addFileToDb(libraryDestination.folderId, copiedFile);
        if (!indexedFile) {
          throw new CopyIndexError(`Copied but failed to index ${copiedFile}`);
        }
      }
      return { file, copiedFile };
    },
  );
  const successCount = copyResults.filter(result => result.status === 'fulfilled').length;
  const indexFailureCount = copyResults.filter(
    result => result.status === 'rejected' && result.reason instanceof CopyIndexError,
  ).length;
  const copyFailureCount = copyResults.filter(
    result => result.status === 'rejected' && !(result.reason instanceof CopyIndexError),
  ).length;

  if (successCount > 0) {
    toast.success(t('msgbox.copy_to_folder.success', { source: sourceLabel, dest: destLabel }));
    if (libraryDestination) {
      await refreshAffectedAlbums([libraryDestination.albumId]);
      await refreshLibraryTotalCount();
      await tauriEmit('refresh-content');
    }
  }
  if (copyFailureCount > 0) {
    toast.error(t('msgbox.copy_to_folder.error', { source: sourceLabel, dest: destLabel }));
  }
  if (indexFailureCount > 0) {
    toast.error(t('msgbox.copy_to_folder.index_error', {
      count: indexFailureCount.toLocaleString(),
    }));
  }
}

async function handleDropUrls(
  urls: string[],
  resolvedDestination?: { albumId: number; folderId: number; folderPath: string },
) {
  const destination = resolvedDestination || await resolveCurrentAlbumImportDestination();
  if (!destination) return;
  const { albumId, folderId, folderPath } = destination;
  let imported = 0;
  for (const url of urls) {
    try {
      const file = await importUrl(url, folderId, folderPath);
      if (file) imported++;
    } catch (e) {
      console.error('Failed to import URL:', url, e);
    }
  }
  if (imported > 0) {
    await refreshImportedFiles(albumId);
    toast.success(t('msgbox.drop_import.success', { count: imported }));
  } else {
    toast.warning(t('msgbox.drop_import.no_files'));
  }
}

const getDeleteFileSuccessMessage = (fileName: string, permanently: boolean) =>
  permanently
    ? localeMsg.value.msgbox.permanent_delete.file_success.replace('{file}', fileName)
    : localeMsg.value.msgbox.move_to_trash.file_success.replace('{file}', fileName);

const getDeleteFilesSuccessMessage = (count: number, permanently: boolean) =>
  permanently
    ? localeMsg.value.msgbox.permanent_delete.files_success.replace('{count}', count.toLocaleString())
    : localeMsg.value.msgbox.move_to_trash.files_success.replace('{count}', count.toLocaleString());

const getDeleteFileErrorMessage = (permanently: boolean) =>
  permanently
    ? localeMsg.value.msgbox.permanent_delete.file_error
    : localeMsg.value.msgbox.move_to_trash.file_error;

const getDeleteFilesErrorMessage = (permanently: boolean) =>
  permanently
    ? localeMsg.value.msgbox.permanent_delete.files_error
    : localeMsg.value.msgbox.move_to_trash.files_error;

const onTrashAllDuplicates = async () => {
  try {
    const permanently = deletePermanently.value;
    const result = await dedupDelete({ deleteAll: true, permanently });
    const deletedCount = Number(result?.deletedCount || 0);
    const failedCount = Number(result?.failedCount || 0);

    if (deletedCount > 0) {
      await updateContent(true);
      await dedupPaneRef.value?.refreshGroups();
      toast.success(getDeleteFilesSuccessMessage(deletedCount, permanently));
    }
    if (failedCount > 0) {
      toast.error(getDeleteFilesErrorMessage(permanently));
    }
    if (deletedCount === 0 && failedCount === 0) {
      toast.warning(localeMsg.value.info_panel.dedup.no_removable_files);
    }
  } catch (error) {
    console.error('Failed to delete all removable duplicates:', error);
    toast.error(getDeleteFilesErrorMessage(deletePermanently.value));
  } finally {
    closeTrashMsgbox();
  }
};

const handleTrashMsgboxOk = async () => {
  if (isTrashDeleting.value) return;
  isTrashDeleting.value = true;
  try {
    if (isDedupBulkTrash.value) {
      await onTrashAllDuplicates();
    } else {
      await onTrashFile();
    }
  } finally {
    isTrashDeleting.value = false;
  }
};

const onTrashFile = async (retryItemsOverride: any[] = []) => {
  permanentDeleteChecked.value = deletePermanently.value;
  const permanently = deletePermanently.value;
  const deletedFileIds: number[] = [];
  const affectedAlbumIds = new Set<number>();
  let failedDeleteCount = 0;
  let otherFailureCount = 0;
  pendingTrashFailedItems.value = [];
  pendingTrashFailedDedupGroupKey.value = '';
  pendingTrashFailedOtherFailureCount.value = 0;
  const shouldUpdateDedup =
    isDedupPanelOpen.value &&
    !!dedupTrashGroupKey.value;
  const isSimilarDedupTrash = dedupTrashGroupKey.value.startsWith('similar:');
  const currentDedupGroupId = Number(
    isSimilarDedupTrash
      ? dedupTrashGroupKey.value.slice('similar:'.length)
      : dedupTrashGroupKey.value,
  );
  try {
    if (dedupDeleteFileIds.value.length > 0) {
      const ids = [...dedupDeleteFileIds.value];
      if (permanently || isSimilarDedupTrash) {
        const selectedItems = (await Promise.all(ids.map(async (id) =>
          fileList.value.find(file => Number(file?.id) === id) || getFileInfo(id)
        ))).filter((file): file is any => !!file?.id && !!file.file_path);
        const result = await batchDeleteFiles(
          selectedItems.map(item => ({ fileId: item.id, filePath: item.file_path })),
          permanently,
        );
        if (!result) throw new Error(`Failed to ${permanently ? 'permanently delete' : 'trash'} dedup files`);
        const deletedIdSet = new Set(result.deletedFileIds.map((id: any) => Number(id)));
        const deletedItems = selectedItems.filter(item => deletedIdSet.has(Number(item.id)));
        failedDeleteCount = Number(result.failedCount || 0) + (ids.length - selectedItems.length);
        if (!permanently && isSimilarDedupTrash) {
          const trashFailedIdSet = new Set(
            Array.isArray(result.trashFailedFileIds)
              ? result.trashFailedFileIds.map((id: any) => Number(id)).filter((id: number) => id > 0)
              : [],
          );
          if (trashFailedIdSet.size > 0) {
            pendingTrashFailedDedupGroupKey.value = dedupTrashGroupKey.value;
            pendingTrashFailedItems.value = selectedItems.filter(item => trashFailedIdSet.has(Number(item.id)));
            otherFailureCount = Math.max(0, failedDeleteCount - trashFailedIdSet.size);
            pendingTrashFailedOtherFailureCount.value = otherFailureCount;
          }
        }

        if (failedDeleteCount > 0 && deletedItems.length === 0) {
          throw new Error(`Failed to ${permanently ? 'permanently delete' : 'trash'} dedup files`);
        }

        deletedItems.forEach(item => affectedAlbumIds.add(Number(item.album_id || 0)));
        deletedFileIds.push(...deletedItems.map(item => item.id));
      } else {
        const result = await dedupDelete({ fileIds: ids });
        if (result !== undefined) {
          const resultDeletedIds = Array.isArray(result?.deletedFileIds)
            ? result.deletedFileIds.map((id: any) => Number(id)).filter((id: number) => id > 0)
            : [];
          const trashFailedIdSet = new Set(
            Array.isArray(result?.trashFailedFileIds)
              ? result.trashFailedFileIds.map((id: any) => Number(id)).filter((id: number) => id > 0)
              : [],
          );
          deletedFileIds.push(...resultDeletedIds);
          const deletedIdSet = new Set(deletedFileIds);
          fileList.value
            .filter(file => deletedIdSet.has(Number(file?.id)))
            .forEach(file => affectedAlbumIds.add(Number(file.album_id || 0)));
          failedDeleteCount = Number(result?.failedCount || 0);
          if (trashFailedIdSet.size > 0) {
            pendingTrashFailedDedupGroupKey.value = dedupTrashGroupKey.value;
            pendingTrashFailedItems.value = getFileItemsByIds(ids).filter(item => trashFailedIdSet.has(Number(item.id)));
            otherFailureCount = Math.max(0, failedDeleteCount - trashFailedIdSet.size);
            pendingTrashFailedOtherFailureCount.value = otherFailureCount;
          }
          if (deletedFileIds.length === 0) {
            failedDeleteCount = Math.max(1, failedDeleteCount);
          }
        } else {
          throw new Error('Failed to trash dedup files');
        }
      }

      if (failedDeleteCount > 0 && deletedFileIds.length === 0 && pendingTrashFailedItems.value.length === 0) {
        throw new Error(`Failed to ${permanently ? 'permanently delete' : 'trash'} dedup files`);
      }

      const deletedIdSet = new Set(deletedFileIds);
      fileList.value = fileList.value.filter((f) => !deletedIdSet.has(Number(f?.id)));
      totalFileCount.value = fileList.value.length;
      totalFileSize.value = fileList.value.reduce((total, file) => total + Number(file?.size || 0), 0);
      selectedItemIndex.value = fileList.value.length > 0 ? Math.min(selectedItemIndex.value, fileList.value.length - 1) : -1;
    }
    else if (selectMode.value && selectedCount.value > 0) {     // multi-select mode
      const selectedItems = retryItemsOverride.length > 0
        ? retryItemsOverride
        : await getActionableSelectedItemsForAction();
      if (!selectedItems) return;
      const result = await batchDeleteFiles(
        selectedItems.map(item => ({ fileId: item.id, filePath: item.file_path })),
        permanently,
      );
      if (!result) {
        throw new Error(`Failed to ${permanently ? 'permanently delete' : 'trash'} selected files`);
      }
      const deletedIdSet = new Set(result.deletedFileIds.map((id: any) => Number(id)));
      const deletedItems = selectedItems.filter(item => deletedIdSet.has(Number(item.id)));
      failedDeleteCount = Number(result.failedCount || 0);
      const trashFailedIdSet = new Set(
        Array.isArray(result.trashFailedFileIds)
          ? result.trashFailedFileIds.map((id: any) => Number(id))
          : [],
      );

      if (failedDeleteCount > 0 && deletedItems.length === 0 && trashFailedIdSet.size === 0) {
        throw new Error(`Failed to ${permanently ? 'permanently delete' : 'trash'} selected files`);
      }

      deletedItems.forEach(item => affectedAlbumIds.add(Number(item.album_id || 0)));
      deletedFileIds.push(...deletedItems.map(item => item.id));
      const remainingSelectedIds = new Set(
        selectedItems
          .filter(item => !deletedIdSet.has(Number(item.id)))
          .map(item => Number(item.id)),
      );
      fileList.value = fileList.value.filter((f) => !deletedIdSet.has(Number(f?.id)));
      totalFileCount.value = fileList.value.length;
      totalFileSize.value = fileList.value.reduce((total, file) => total + Number(file?.size || 0), 0);
      selectedItemIndex.value = fileList.value.length > 0 ? Math.min(selectedItemIndex.value, fileList.value.length - 1) : -1;
      rebuildSelectionAfterListMutation(remainingSelectedIds);
      if (!permanently && trashFailedIdSet.size > 0) {
        pendingTrashFailedItems.value = selectedItems.filter(item => trashFailedIdSet.has(Number(item.id)));
        otherFailureCount = Math.max(0, failedDeleteCount - trashFailedIdSet.size);
        pendingTrashFailedOtherFailureCount.value = otherFailureCount;
      }
    } 
    else if(selectedItemIndex.value >= 0) {               // single select mode
      const selectedFile = retryItemsOverride[0] || fileList.value[selectedItemIndex.value];
      const deletedFileName = selectedFile?.name || '';
      const result = await deleteFileAlways(selectedFile, permanently);
      const deletedIdSet = new Set(result.deletedFileIds.map((id: any) => Number(id)));
      const trashFailedIdSet = new Set(
        Array.isArray(result.trashFailedFileIds)
          ? result.trashFailedFileIds.map((id: any) => Number(id))
          : [],
      );
      if (!permanently && trashFailedIdSet.has(Number(selectedFile.id))) {
        pendingTrashFailedItems.value = [selectedFile];
        throw new Error(`Failed to trash file: ${selectedFile.file_path}`);
      }
      if (!deletedIdSet.has(Number(selectedFile.id))) {
        throw new Error(`Failed to ${permanently ? 'permanently delete' : 'trash'} file: ${selectedFile.file_path}`);
      }
      affectedAlbumIds.add(Number(selectedFile.album_id || 0));
      deletedFileIds.push(selectedFile.id);
      failedDeleteCount = Number(result.failedCount || 0);
      removeFromFileList(selectedItemIndex.value);
      if (failedDeleteCount === 0) {
        toast.success(getDeleteFileSuccessMessage(deletedFileName, permanently));
      }
    }

    await refreshGroupedRowsAfterDelete(deletedFileIds);
    await refreshAffectedAlbums(Array.from(affectedAlbumIds));
    await refreshLibraryTotalCount();

    // Search results keep their relevance order and never use date groups.
    if (isSearchLikeView.value || tempViewMode.value === 'similar') {
      timelineData.value = [];
    } else {
      getCurrentQueryTimeLine().then(data => {
        timelineData.value = data;
      });
    }

    if (deletedFileIds.length > 0) {
      const compareFileCount = removeDeletedFilesFromImageViewerSession(deletedFileIds);
      tauriEmit('files-deleted', {
        source: 'content',
        fileIds: deletedFileIds,
        fileCount: fileList.value.length,
        compareFileCount,
        selectedIndex: selectedItemIndex.value,
      });
    }

    if ((selectMode.value || isDedupTrash.value) && deletedFileIds.length > 0) {
      toast.success(
        getDeleteFilesSuccessMessage(deletedFileIds.length, permanently)
      );
    }

    if (failedDeleteCount > 0) {
      if (!permanently && pendingTrashFailedItems.value.length > 0) {
        if (pendingTrashFailedOtherFailureCount.value > 0) {
          toast.error(
            (dedupDeleteFileIds.value.length > 0 || selectMode.value)
              ? getDeleteFilesErrorMessage(permanently)
              : getDeleteFileErrorMessage(permanently)
          );
        }
        showTrashFailedMsgbox.value = true;
      } else {
        toast.error(
          (dedupDeleteFileIds.value.length > 0 || selectMode.value)
            ? getDeleteFilesErrorMessage(permanently)
            : getDeleteFileErrorMessage(permanently)
        );
      }
    }

    closeTrashMsgbox();
    updateSelectedImage(selectedItemIndex.value);

    if (shouldUpdateDedup && deletedFileIds.length > 0) {
      if (isSimilarDedupTrash) {
        dedupPaneRef.value?.applyDeletedSimilarFiles(currentDedupGroupId, deletedFileIds);
      } else {
        dedupPaneRef.value?.applyDeletedFiles(currentDedupGroupId, deletedFileIds);
      }
    }
  } catch (error) {
    console.error(`Failed to ${permanently ? 'permanently delete' : 'trash'} file(s):`, error);
    if (!permanently && pendingTrashFailedItems.value.length > 0) {
      if (pendingTrashFailedOtherFailureCount.value > 0) {
        toast.error(
          (dedupDeleteFileIds.value.length > 0 || selectMode.value)
            ? getDeleteFilesErrorMessage(permanently)
            : getDeleteFileErrorMessage(permanently)
        );
      }
      showTrashMsgbox.value = false;
      showTrashFailedMsgbox.value = true;
      return;
    }
    toast.error(
      (dedupDeleteFileIds.value.length > 0 || selectMode.value)
        ? getDeleteFilesErrorMessage(permanently)
        : getDeleteFileErrorMessage(permanently)
    );
  }
}

// Remove a file from disk first. Keep the DB row if the filesystem operation fails.
async function deleteFileAlways(file: any, permanently = false) {
  const deletedFile = permanently
    ? await deleteFilePermanently(file.id, file.file_path)
    : await deleteFile(file.id, file.file_path);
  if (deletedFile && Array.isArray(deletedFile.deletedFileIds)) {
    console.log(`clickDeleteFile - ${permanently ? 'permanently deleted' : 'trashed'} file:`, file.file_path);
    return deletedFile;
  } else {
    throw new Error(`Failed to ${permanently ? 'permanently delete' : 'trash'} file: ${file.file_path}`);
  }
}

// remove an file item from the list and update the selected item index
function removeFromFileList(index: number = 0) {
  // remove file from list
  fileList.value.splice(index, 1);
  
  // update total file count and size
  totalFileCount.value = fileList.value.length;
  totalFileSize.value = fileList.value.reduce((total, file) => total + Number(file?.size || 0), 0);
  
  // update selected item index (ensure it's always a valid number)
  if (fileList.value.length > 0) {
    selectedItemIndex.value = Math.min(index, fileList.value.length - 1);
  } else {
    selectedItemIndex.value = -1;
  }
}

async function refreshGroupedRowsAfterDelete(fileIds: number[]) {
  if (!groupedModeActive.value || fileIds.length === 0) return;

  // Search builds its filename and visual-match groups client-side. The generic
  // grouping query deliberately excludes Search, so rebuild the unified result
  // after a deletion instead of resetting those groups.
  if (config.main.sidebarIndex === SIDEBAR.SEARCH && libConfig.search.searchText) {
    await getUnifiedSearchFileList(libConfig.search.searchText, currentContentRequestId);
    return;
  }

  pendingRestoreScrollTop.value = gridViewRef.value?.getScrollTop() ?? null;
  await initializeGroupedFileList(currentContentRequestId);
}

// update the file info from the file
const updateFile = async (file: any, showToast = false) => {
  try {
    const updatedFile = await updateFileInfo(file.id, file.file_path);
    if (updatedFile) {
      Object.assign(file, updatedFile);
      await updateThumbForFile(file);
      await updateSelectedImage(selectedItemIndex.value);

      // Force Image.vue to reload the saved image by briefly nullifying file_path
      // to trigger its filePath watcher (since the path itself hasn't changed, only the version)
      const savedPath = file.file_path;
      file.file_path = '';
      await nextTick();
      file.file_path = savedPath;

      // Clear CSS filter adjustments after image reload is triggered
      uiStore.clearActiveAdjustments();

      if (showToast) {
        toast.success(localeMsg.value.tooltip.update_image.success);
      }
    } else if (showToast) {
      toast.error(localeMsg.value.tooltip.update_image.failed);
    }
  } catch (err) {
    console.error('Failed to update file info:', err);
    if (showToast) {
      toast.error(localeMsg.value.tooltip.update_image.failed);
    }
  }
}

// force-update the thumbnail for the file
const VIDEO_THUMB_REFRESH_PERCENTS = [50, 90, 10];
const videoThumbRefreshIndex = new Map<number, number>();
const VIDEO_THUMB_REFRESH_MAP_MAX = 1000;

function getNextVideoThumbnailRefreshPercent(file: any) {
  if (file?.file_type !== 2 || !file?.id) return null;
  const fileId = Number(file.id);
  const currentIndex = videoThumbRefreshIndex.get(fileId) ?? 0;
  const percent = VIDEO_THUMB_REFRESH_PERCENTS[currentIndex % VIDEO_THUMB_REFRESH_PERCENTS.length];
  videoThumbRefreshIndex.set(fileId, (currentIndex + 1) % VIDEO_THUMB_REFRESH_PERCENTS.length);
  // Evict oldest entries when the map grows too large
  if (videoThumbRefreshIndex.size > VIDEO_THUMB_REFRESH_MAP_MAX) {
    const first = videoThumbRefreshIndex.keys().next().value;
    if (first !== undefined) videoThumbRefreshIndex.delete(first);
  }
  return percent;
}

const updateThumbForFile = async (file: any) => {
  file.thumbnail = '';
  clearCachedThumbnailDataUrl(file.id, config.settings.thumbnailSize);
  const thumb = await getFileThumb(
    file.id,
    file.file_path,
    file.file_type,
    file.e_orientation || 0,
    config.settings.thumbnailSize,
    true,
    getNextVideoThumbnailRefreshPercent(file)
  );
  if (thumb) {
    if (thumb.error_code === 0 || thumb.error_code === 2) {
      file.thumbnail = getThumbnailDataUrl(thumb, thumbnailPlaceholder, true, config.settings.thumbnailSize, file.file_path, Number(file.modified_at || 0));
    } else if (thumb.error_code === 1) {
      file.thumbnail = thumbnailPlaceholder;
    }
  }
}

const syncFileMetaToImageViewer = async (fileId: number, changes: Record<string, any>) => {
  if (!fileId || !changes || Object.keys(changes).length === 0) return;
  tauriEmit('message-from-content', {
    message: 'update-file-meta',
    fileId,
    changes,
  });
};

function handleDedupCullingStatusUpdated(fileId: number, cullingFlag: number) {
  const file = fileList.value.find(item => Number(item.id) === Number(fileId));
  if (file) file.culling_flag = cullingFlag;
  void syncFileMetaToImageViewer(fileId, { culling_flag: cullingFlag });
  void tauriEmit('culling-status-updated', { fileIds: [fileId], cullingFlag });
}

type SavedFilePayload = {
  saveAsNew?: boolean;
  filePath?: string;
  saveAsContext?: SaveAsContext | null;
};

const insertIndexedFileIntoList = async (indexedFile: any) => {
  if (groupedModeActive.value) return false;
  const position = await getCurrentQueryFilePosition(indexedFile.id);
  if (position === null || position < 0) {
    return false;
  }

  const nextFile = {
    ...indexedFile,
    isSelected: false,
    rotate: indexedFile.rotate || 0,
  };

  const existingIndex = fileList.value.findIndex((file: any) => {
    const sameId = Number(file?.id || 0) === Number(indexedFile.id || 0);
    const samePath = file?.file_path && indexedFile.file_path && file.file_path === indexedFile.file_path;
    return sameId || samePath;
  });

  if (existingIndex >= 0) {
    const previousSize = Number(fileList.value[existingIndex]?.size || 0);
    fileList.value.splice(existingIndex, 1, nextFile);
    totalFileSize.value += Number(nextFile.size || 0) - previousSize;
    selectedItemIndex.value = existingIndex;
    markDedupSourceUpdated(currentContentRequestId);

    await nextTick();
    const updatedFile = fileList.value[existingIndex];
    if (!updatedFile) {
      return false;
    }
    await updateThumbForFile(updatedFile);
    updateSelectedImage(existingIndex);
    openImageViewer(existingIndex, false, false);
    return true;
  }

  totalFileCount.value += 1;
  totalFileSize.value += nextFile.size || 0;
  fileList.value.splice(position, 0, nextFile);
  selectedItemIndex.value = position;
  markDedupSourceUpdated(currentContentRequestId);

  await nextTick();
  const insertedFile = fileList.value[position];
  if (!insertedFile) {
    return false;
  }
  await updateThumbForFile(insertedFile);
  updateSelectedImage(position);
  openImageViewer(position, false, false);
  return true;
};

const indexAndInsertSavedFile = async (filePath: string, saveAsContext: SaveAsContext | null = null) => {
  const currentFile = fileList.value[selectedItemIndex.value];
  const folderId = Number(saveAsContext?.folderId || currentFile?.folder_id || 0);
  if (folderId <= 0) return false;

  const indexedFile = await addFileToDb(folderId, filePath);
  if (!indexedFile) return false;

  const fileId = Number(indexedFile.id || 0);
  if (fileId > 0 && saveAsContext?.collectionId) {
    try {
      await addFilesToCollection(saveAsContext.collectionId, [fileId]);
    } catch (error) {
      console.error('Failed to add saved file to collection:', error);
    }
  } else if (fileId > 0 && saveAsContext?.tagId) {
    const result = await addTagToFile(fileId, saveAsContext.tagId);
    if (result === null) {
      console.error('Failed to add saved file tag:', saveAsContext.tagId);
    }
  }

  return insertIndexedFileIntoList(indexedFile);
};

// toggle the selected file's favorite status (selectMode = false)
const toggleFavorite = async () => {
  if (selectedItemIndex.value >= 0) {
    const item = fileList.value[selectedItemIndex.value];
    item.is_favorite = !item.is_favorite;
    // update the favorite status in the database
    await setFileFavorite(item.id, item.is_favorite);
    syncFileMetaToImageViewer(item.id, { is_favorite: item.is_favorite });
  }
};

// set selected files' favorite status (selectMode = true)
const selectModeSetFavorites = async (isFavorite: boolean) => {
  if (selectMode.value && selectedCount.value > 0) {
    const items = await getActionableSelectedItemsForAction();
    if (!items) return;
    if (!await confirmLargeBatch(items.length)) return;
    const result = await batchUpdateFileMetadata({
      fileIds: items.map(item => item.id),
      isFavorite,
    });
    if (result === null) return;
    items.forEach(item => {
      item.is_favorite = isFavorite;
    });
    const activeItem = fileList.value[selectedItemIndex.value];
    if (activeItem?.isSelected) {
      syncFileMetaToImageViewer(activeItem.id, { is_favorite: isFavorite });
    }
  }
}

const toggleSelectModeFavorite = async () => {
  if (!selectMode.value || selectedCount.value === 0) return;
  const selectedItems = await getActionableSelectedItemsForAction();
  if (!selectedItems || selectedItems.length === 0) return;
  const shouldFavorite = !selectedItems.every(item => Boolean(item.is_favorite));
  await selectModeSetFavorites(shouldFavorite);
};

const setSelectedFileRating = async (rating: number) => {
  if (selectedItemIndex.value >= 0) {
    const item = fileList.value[selectedItemIndex.value];
    const normalized = item.rating === rating ? 0 : rating;
    item.rating = normalized;
    await setFileRating(item.id, normalized);
    syncFileMetaToImageViewer(item.id, { rating: normalized });
  }
};

const selectModeSetRatings = async (rating: number) => {
  if (selectMode.value && selectedCount.value > 0) {
    const normalized = Math.max(0, Math.min(5, rating));
    const items = await getActionableSelectedItemsForAction();
    if (!items) return;
    if (!await confirmLargeBatch(items.length)) return;
    const result = await batchUpdateFileMetadata({
      fileIds: items.map(item => item.id),
      rating: normalized,
    });
    if (result === null) return;
    items.forEach(item => {
      item.rating = normalized;
    });
    const activeItem = fileList.value[selectedItemIndex.value];
    if (activeItem?.isSelected) {
      syncFileMetaToImageViewer(activeItem.id, { rating: normalized });
    }
  }
}

const setSelectedFileCullingFlag = async (cullingFlag: number) => {
  if (selectedItemIndex.value < 0) return;
  const item = fileList.value[selectedItemIndex.value];
  if (!item) return;
  const normalized = Math.max(0, Math.min(2, cullingFlag));
  const previous = Number(item.culling_flag ?? item.cullingFlag ?? 0);
  item.culling_flag = normalized;
  const result = await setFileCullingFlag(item.id, normalized);
  if (result === null) {
    item.culling_flag = previous;
    return;
  }
  syncFileMetaToImageViewer(item.id, { culling_flag: normalized });
  void tauriEmit('culling-status-updated', { fileIds: [item.id], cullingFlag: normalized });
};

const selectModeSetCullingFlags = async (cullingFlag: number) => {
  if (!selectMode.value || selectedCount.value === 0) return;
  const items = await getActionableSelectedItemsForAction();
  if (!items) return;
  if (!await confirmLargeBatch(items.length)) return;
  const normalized = Math.max(0, Math.min(2, cullingFlag));
  const result = await batchUpdateFileMetadata({
    fileIds: items.map(item => item.id),
    cullingFlag: normalized,
  });
  if (result === null) return;
  items.forEach(item => {
    item.culling_flag = normalized;
  });
  const activeItem = fileList.value[selectedItemIndex.value];
  if (activeItem?.isSelected) {
    syncFileMetaToImageViewer(activeItem.id, { culling_flag: normalized });
  }
  void tauriEmit('culling-status-updated', { fileIds: items.map(item => item.id), cullingFlag: normalized });
};

function removeHiddenFromGroupedRows(hiddenIdSet: Set<number>) {
  if (!groupedModeActive.value || hiddenIdSet.size === 0) return;
  const nextGroups: any[] = [];
  const nextRows: any[] = [];
  const nextFileList: any[] = [];
  let totalRemovedSize = 0;
  peopleFileIndexes.clear();
  fileIdToGroupId.clear();

  for (const group of groupedTimelineGroups.value) {
    const oldHeader = Number(group.rowIndex || 0);
    const oldCount = Number(group.count || 0);
    const headerRow = groupedRows.value[oldHeader];
    const keptItemRows: any[] = [];
    let groupRemovedSize = 0;

    for (let offset = 1; offset <= oldCount; offset++) {
      const row = groupedRows.value[oldHeader + offset];
      if (isItemRow(row) && row.file && hiddenIdSet.has(Number(row.file.id))) {
        groupRemovedSize += Number(row.file.size || 0);
        continue;
      }
      keptItemRows.push(row);
    }

    totalRemovedSize += groupRemovedSize;
    if (keptItemRows.length === 0) {
      groupMetaMap.delete(String(group.groupId || ''));
      continue;
    }

    const newHeaderIndex = nextRows.length;
    const newCount = keptItemRows.length;
    const newSize = Math.max(0, Number(group.size || 0) - groupRemovedSize);
    const nextGroup = {
      ...group,
      rowIndex: newHeaderIndex,
      count: newCount,
      size: newSize,
    };
    nextGroups.push(nextGroup);
    groupMetaMap.set(String(nextGroup.groupId || ''), {
      count: newCount,
      size: newSize,
    });
    nextRows.push(
      headerRow && isGroupRow(headerRow)
        ? { ...headerRow, count: newCount, size: newSize }
        : createGroupHeaderRow(nextGroup),
    );

    for (const row of keptItemRows) {
      const newFileIndex = nextFileList.length;
      if (isItemRow(row) && row.file && !row.isPlaceholder) {
        const fileId = Number(row.file.id || 0);
        nextFileList.push(row.file);
        nextRows.push({
          ...row,
          file_index: newFileIndex,
          file: row.file,
        });
        if (isPeopleAllQuery() && fileId > 0) {
          notePeopleFileIndex(fileId, newFileIndex);
        }
        const groupId = String(row.group_id || nextGroup.groupId || '');
        if (groupId && fileId > 0) {
          fileIdToGroupId.set(fileId, groupId);
        }
      } else {
        nextFileList.push({
          id: `ph-${newFileIndex}`,
          isPlaceholder: true,
          name: '',
          size: 0,
        });
        nextRows.push(row || {
          id: `grouped-ph-${nextRows.length}`,
          isPlaceholder: true,
        });
      }
    }
  }

  groupedTimelineGroups.value = nextGroups;
  groupedRows.value = nextRows;
  totalRowCount.value = nextRows.length;
  fileList.value = nextFileList;
  totalFileCount.value = nextFileList.length;
  totalFileSize.value = Math.max(0, totalFileSize.value - totalRemovedSize);
  if (nextFileList.length > 0) {
    selectedItemIndex.value = Math.min(Math.max(0, selectedItemIndex.value), nextFileList.length - 1);
    ensureGroupedFileAtIndex(selectedItemIndex.value);
  } else {
    selectedItemIndex.value = -1;
  }
}

const setFilesHiddenState = async (isHidden: boolean) => {
  const hiddenIds: number[] = [];
  const affectedAlbumIds = new Set<number>();
  if (selectMode.value && selectedCount.value > 0) {
    const items = await getActionableSelectedItemsForAction();
    if (!items || items.length === 0) return;
    if (!await confirmLargeBatch(items.length)) return;
    const result = await batchUpdateFileMetadata({
      fileIds: items.map(item => item.id),
      isHidden,
    });
    if (result === null) return;
    items.forEach(item => {
      item.is_hidden = isHidden;
      hiddenIds.push(Number(item.id));
      affectedAlbumIds.add(Number(item.album_id || 0));
    });
  } else if (selectedItemIndex.value >= 0) {
    const item = fileList.value[selectedItemIndex.value];
    if (!item) return;
    const result = await setFileHidden(item.id, isHidden);
    if (result === null) return;
    item.is_hidden = isHidden;
    hiddenIds.push(Number(item.id));
    affectedAlbumIds.add(Number(item.album_id || 0));
  } else {
    return;
  }
  clearFolderFileCounts();
  uiStore.clearCountUpdateRequest();
  libConfig.clearLazySidebarCounts();
  if (!config.settings.showHiddenPictures && isHidden && hiddenIds.length > 0) {
    const hiddenIdSet = new Set(hiddenIds);
    if (groupedModeActive.value) {
      removeHiddenFromGroupedRows(hiddenIdSet);
      if (selectMode.value) {
        rebuildSelectionAfterListMutation(new Set());
      }
      await nextTick();
      gridViewRef.value?.refreshLayout?.();
    } else if (selectMode.value) {
      fileList.value = fileList.value.filter(f => !hiddenIdSet.has(Number(f?.id)));
      totalFileCount.value = fileList.value.length;
      totalFileSize.value = fileList.value.reduce((total, file) => total + Number(file?.size || 0), 0);
      selectedItemIndex.value = fileList.value.length > 0 ? Math.min(selectedItemIndex.value, fileList.value.length - 1) : -1;
      rebuildSelectionAfterListMutation(new Set());
    } else if (selectedItemIndex.value >= 0) {
      removeFromFileList(selectedItemIndex.value);
    }
    updateSelectedImage(selectedItemIndex.value);
  }
  // The native grid draws People/Folders itself: re-read its rows in place, so a hidden photo
  // leaves it (or, with Hidden Pictures shown, is drawn dimmed) without the view moving.
  if (nativeGridOn.value) void nativeGridRefresh();
  void loadFolderSections(true);
  void refreshAffectedAlbums(Array.from(affectedAlbumIds));
  void refreshLibraryTotalCount();
};

// slide show
let slideShowIntervalId: NodeJS.Timeout | null = null;

function toggleSlideShow() {
  isSlideShow.value = !isSlideShow.value;
  if (isSlideShow.value) {
    startSlideShow();
  } else {
    stopSlideShow();
  }
}

// Shift+P / Ctrl+4: from the grid the slideshow opens in the quick preview.
function toggleLibrarySlideShow() {
  if (!showQuickView.value && !isFilmstripView.value) {
    showQuickView.value = true;
    quickViewZoomFit.value = true;
  }
  toggleSlideShow();
}

// View-menu chords in the Library (LAP-101): Ctrl+1 / Ctrl+2 small / normal thumbnails, Ctrl+5 the timeline.
const LIBRARY_VIEW_ACTIONS = ['view.thumbnailsSmall', 'view.thumbnailsNormal', 'view.timeline'] as const;
function runLibraryViewAction(actionId: typeof LIBRARY_VIEW_ACTIONS[number]) {
  if (actionId === 'view.timeline') {
    if (!isPersonView.value && !showQuickView.value) showDateHistogram.value = !showDateHistogram.value;
    return;
  }
  if (getActivePreviewMode() !== 'none' || isMapView.value) return;
  if (actionId === 'view.thumbnailsSmall') gridSizePosition.value = 0;
  else setGridSize(PICASA_FACE_TILE_PX);
}

// The View menu runs the same actions as the keys.
function runMenuShortcut(actionId: ShortcutActionId) {
  if (uiStore.inputStack.length > 0) return;
  if ((LIBRARY_VIEW_ACTIONS as readonly string[]).includes(actionId)) {
    runLibraryViewAction(actionId as typeof LIBRARY_VIEW_ACTIONS[number]);
    return;
  }
  const file = fileList.value[selectedItemIndex.value];
  if (!file) return;
  if (actionId === 'file.editImage') void openImageEditor(selectedItemIndex.value);
  else if (actionId === 'slideshow.toggle') toggleLibrarySlideShow();
}

function clearSlideShowTimer() {
  if (slideShowIntervalId) {
    clearInterval(slideShowIntervalId);
    slideShowIntervalId = null;
  }
}

// Check if current file is a video
function isCurrentFileVideo() {
  const currentFile = fileList.value[selectedItemIndex.value];
  return currentFile?.file_type === 2;
}

// Advance to next slide (handles looping)
function advanceSlideShow() {
  if (fileList.value.length === 0) return;
  
  if (selectedItemIndex.value >= fileList.value.length - 1) {
    selectedItemIndex.value = 0; // Loop
  } else {
    selectedItemIndex.value++;
  }
  
  // Schedule next advance based on file type
  scheduleNextSlide();
}

// Schedule the next slide transition
function scheduleNextSlide() {
  clearSlideShowTimer();
  
  if (!isSlideShow.value) return;
  
  // If current file is video, don't set timer - video's ended event will trigger next
  if (isCurrentFileVideo()) {
    return;
  }
  
  // For images, use the configured interval
  const interval = getSlideShowInterval(config.settings.slideShowInterval) * 1000;
  slideShowIntervalId = setTimeout(() => {
    advanceSlideShow();
  }, interval);
}

function startSlideShow() {
  scheduleNextSlide();
}

function stopSlideShow() {
  isSlideShow.value = false;
  clearSlideShowTimer();
}

// Called when video ends in slideshow mode
function handleSlideshowNext() {
  if (isSlideShow.value) {
    advanceSlideShow();
  }
}

watch(() => config.settings.slideShowInterval, () => {
  if (isSlideShow.value && !isCurrentFileVideo()) {
    scheduleNextSlide();
  }
});

const refreshEditedFile = async (sourceId: number, filePath?: string, resetRotate = false) => {
  if (sourceId <= 0) return null;
  const refreshed = await getFileInfo(sourceId);
  if (!refreshed) return null;
  if (resetRotate && Number(refreshed.rotate || 0) !== 0) {
    await setFileRotate(sourceId, 0);
    refreshed.rotate = 0;
  }
  clearCachedThumbnailDataUrl(sourceId, config.settings.thumbnailSize);
  clearPreviewPreloadCache(filePath || refreshed.file_path);
  refreshed.thumbnail = getLapUrl(sourceId, true, config.settings.thumbnailSize, Number(refreshed.modified_at || 0), refreshed.edits);
  for (const file of fileList.value) {
    if (Number(file.id) === sourceId) {
      Object.assign(file, refreshed);
    }
  }
  await syncFileMetaToImageViewer(sourceId, { edits: refreshed.edits, rotate: refreshed.rotate });
  return refreshed;
};

const getTargetImageFileIds = async (): Promise<number[] | null> => {
  if (selectMode.value && selectedCount.value > 0) {
    const items = await getActionableSelectedItemsForAction();
    if (!items) return null;
    const imageItems = items.filter(item => item.file_type === 1 || item.file_type === 3);
    if (imageItems.length === 0) return [];
    if (!await confirmLargeBatch(imageItems.length)) return null;
    return imageItems.map(item => Number(item.id)).filter(id => id > 0);
  } else if (selectedItemIndex.value >= 0) {
    const file = fileList.value[selectedItemIndex.value];
    if (file && (file.file_type === 1 || file.file_type === 3)) {
      return [Number(file.id)].filter(id => id > 0);
    }
  }
  return [];
};

const onCopyAllEffects = async () => {
  if (selectedItemIndex.value < 0) return;
  const file = fileList.value[selectedItemIndex.value];
  if (!file || (file.file_type !== 1 && file.file_type !== 3)) return;
  const fileId = Number(file.id);
  if (!fileId) return;
  try {
    const effects = await invoke('copy_all_effects', { fileId });
    copiedEffects.value = effects;
    toast.success(t('menu.file.effects_copied'));
  } catch (error) {
    console.error('Failed to copy effects:', error);
    toast.error(t('menu.file.copy_failed'));
  }
};

const onCopyAllEffectsSelection = async () => {
  const items = await getActionableSelectedItemsForAction();
  const imageItems = (items || []).filter(item => item.file_type === 1 || item.file_type === 3);
  if (imageItems.length !== 1) return;
  const fileId = Number(imageItems[0].id);
  if (!fileId) return;
  try {
    const effects = await invoke('copy_all_effects', { fileId });
    copiedEffects.value = effects;
    toast.success(t('menu.file.effects_copied'));
  } catch (error) {
    console.error('Failed to copy effects from selection:', error);
    toast.error(t('menu.file.copy_failed'));
  }
};

const onPasteAllEffects = async () => {
  if (!copiedEffects.value) return;
  if (selectedItemIndex.value < 0) return;
  const file = fileList.value[selectedItemIndex.value];
  if (!file || (file.file_type !== 1 && file.file_type !== 3)) return;
  const fileId = Number(file.id);
  if (!fileId) return;
  try {
    const res = await invoke<{ ok: number[]; failed: { id: number; error: string }[] }>('paste_all_effects', {
      fileIds: [fileId],
      effects: copiedEffects.value,
    });
    if (res?.ok?.length) {
      await Promise.all(res.ok.map(id => refreshEditedFile(id)));
      if (nativeGridOn.value) void nativeGridRefresh();
      toast.success(t('menu.file.effects_pasted'));
    }
    if (res?.failed?.length) {
      toast.error(t('menu.file.batch_edit_failed_count', { count: res.failed.length }));
    }
  } catch (error) {
    console.error('Failed to paste effects:', error);
    toast.error(t('menu.file.paste_failed'));
  }
};

const onPasteAllEffectsSelection = async () => {
  if (!copiedEffects.value) return;
  const fileIds = await getTargetImageFileIds();
  if (!fileIds || fileIds.length === 0) return;
  try {
    const res = await invoke<{ ok: number[]; failed: { id: number; error: string }[] }>('paste_all_effects', {
      fileIds,
      effects: copiedEffects.value,
    });
    if (res?.ok?.length) {
      await Promise.all(res.ok.map(id => refreshEditedFile(id)));
      if (nativeGridOn.value) void nativeGridRefresh();
      toast.success(t('menu.file.effects_pasted'));
    }
    if (res?.failed?.length) {
      toast.error(t('menu.file.batch_edit_failed_count', { count: res.failed.length }));
    }
  } catch (error) {
    console.error('Failed to paste effects on selection:', error);
    toast.error(t('menu.file.paste_failed'));
  }
};

const onBatchEdit = async (op: string) => {
  const fileIds = await getTargetImageFileIds();
  if (!fileIds || fileIds.length === 0) return;
  try {
    const res = await invoke<{ ok: number[]; failed: { id: number; error: string }[] }>('batch_edit_images', {
      fileIds,
      op,
    });
    if (res?.ok?.length) {
      await Promise.all(res.ok.map(id => refreshEditedFile(id)));
      if (nativeGridOn.value) void nativeGridRefresh();
      toast.success(t('menu.file.batch_edit_success'));
    }
    if (res?.failed?.length) {
      toast.error(t('menu.file.batch_edit_failed_count', { count: res.failed.length }));
    }
  } catch (error) {
    console.error(`Failed to batch edit (${op}):`, error);
    toast.error(t('menu.file.batch_edit_failed'));
  }
};

// set file rotate
const clickRotate = () => rotateSelected(90);

const rotateSelected = async (rotateDelta: number) => {
  if (selectMode.value && selectedCount.value === 0) return;
  if (selectMode.value && selectedCount.value > 0) {
    const items = await getActionableSelectedItemsForAction();
    if (!items) return;
    if (!await confirmLargeBatch(items.length)) return;
    const result = await batchUpdateFileMetadata({
      fileIds: items.map(item => item.id),
      rotateDelta,
    });
    if (result === null) return;
    items.forEach(item => {
      item.rotate = (Number(item.rotate) || 0) + rotateDelta;
    });
    const activeItem = fileList.value[selectedItemIndex.value];
    if (activeItem?.isSelected) {
      tauriEmit('message-from-content', { message: 'rotate', fileId: activeItem.id, rotateDelta });
      syncFileMetaToImageViewer(activeItem.id, { rotate: activeItem.rotate });
    }
    return;
  }

  if (selectedItemIndex.value >= 0) {
    fileList.value[selectedItemIndex.value].rotate = (Number(fileList.value[selectedItemIndex.value].rotate) || 0) + rotateDelta;

    // notify the image viewer
    tauriEmit('message-from-content', { message: 'rotate', fileId: fileList.value[selectedItemIndex.value].id, rotateDelta });

    // update the rotate status in the database
    setFileRotate(fileList.value[selectedItemIndex.value].id, fileList.value[selectedItemIndex.value].rotate);
    syncFileMetaToImageViewer(fileList.value[selectedItemIndex.value].id, {
      rotate: fileList.value[selectedItemIndex.value].rotate,
    });
  }
};

// set file tag
const clickTag = async () => {
  console.log('clickTag');
  if (selectMode.value && selectedCount.value === 0) return;
  if (selectMode.value) {
    const items = await getActionableSelectedItemsForAction();
    if (!items) return;
    const fileIds = items.map(file => file.id);
    if (!await confirmLargeBatch(fileIds.length)) return;
    fileIdsToTag.value = fileIds;
  } else if (selectedItemIndex.value >= 0) {
    fileIdsToTag.value = [fileList.value[selectedItemIndex.value].id];
  } else {
    fileIdsToTag.value = [];
  }
  showTaggingDialog.value = true;
}

const clickAddToCollection = async () => {
  if (selectMode.value && selectedCount.value === 0) return;
  if (selectMode.value) {
    const items = await getActionableSelectedItemsForAction();
    if (!items) return;
    if (!await confirmLargeBatch(items.length)) return;
    fileIdsToAddToCollection.value = items.map(file => Number(file.id)).filter(id => id > 0);
  } else if (selectedItemIndex.value >= 0) {
    fileIdsToAddToCollection.value = [Number(fileList.value[selectedItemIndex.value]?.id || 0)].filter(id => id > 0);
  } else {
    fileIdsToAddToCollection.value = [];
  }
  showAddToCollectionDialog.value = fileIdsToAddToCollection.value.length > 0;
};

const onEditComment = async (newComment: any) => {
  if (selectMode.value && selectedCount.value > 0) {
    const items = await getActionableSelectedItemsForAction();
    if (!items) return;
    if (!await confirmLargeBatch(items.length)) return;
    const result = await batchUpdateFileMetadata({
      fileIds: items.map(item => item.id),
      comment: newComment,
    });
    if (result === null) return;
    items.forEach(item => {
      item.comments = newComment;
    });
    const activeItem = fileList.value[selectedItemIndex.value];
    if (activeItem?.isSelected) {
      syncFileMetaToImageViewer(activeItem.id, { comments: newComment });
    }
    showCommentMsgbox.value = false;
    return;
  }

  if (selectedItemIndex.value >= 0) {
    const file = fileList.value[selectedItemIndex.value];
    const result = await editFileComment(file.id, newComment);
    if(result) {
      console.log('onEditComment:', newComment);
      file.comments = newComment;
      showCommentMsgbox.value = false;
      syncFileMetaToImageViewer(file.id, { comments: newComment });
    }
  }
}

const openCommentEditor = () => {
  if ((selectMode.value && selectedCount.value > 0) || (!selectMode.value && selectedItemIndex.value >= 0)) {
    showCommentMsgbox.value = true;
  }
}

const selectAllInCurrentList = async () => {
  if (groupedModeActive.value) {
    const nextCounts: Record<string, number> = {};
    const nextSizes: Record<string, number> = {};
    const ids = await getCurrentQueryFileIds();
    if (!Array.isArray(ids)) {
      toast.error(t('info_panel.selection_load_failed'));
      return;
    }

    selectedFileIds.clear();
    for (const id of Array.isArray(ids) ? ids : []) {
      const fileId = Number(id);
      if (Number.isFinite(fileId) && fileId > 0) selectedFileIds.add(fileId);
    }

    for (const groupId of groupMetaMap.keys()) {
      const meta = groupMetaMap.get(groupId);
      nextCounts[groupId] = Number(meta?.count || 0);
      nextSizes[groupId] = Number(meta?.size || 0);
    }

    for (const file of fileList.value) {
      if (isRealFileItem(file)) file.isSelected = true;
    }
    groupSelectedCountMap.value = nextCounts;
    groupSelectedSizeMap.value = nextSizes;
    selectedCount.value = selectedFileIds.size;
    selectedSize.value = selectedFileIds.size === totalFileCount.value ? totalFileSize.value : Object.values(nextSizes)
      .reduce((total, size) => total + Number(size || 0), 0);
    syncSelectionVersions();
    selectMode.value = true;
    return;
  }

  const hasPlaceholders = fileList.value.some(isPendingFileItem);
  selectedFileIds.clear();
  if (hasPlaceholders) {
    const ids = await getCurrentQueryFileIds();
    if (!Array.isArray(ids)) {
      toast.error(t('info_panel.selection_load_failed'));
      return;
    }
    for (const id of ids) {
      const fileId = Number(id);
      if (Number.isFinite(fileId) && fileId > 0) selectedFileIds.add(fileId);
    }
  }

  let nextSize = 0;
  for (const file of fileList.value) {
    if (!file) continue;
    if (isRealFileItem(file)) {
      file.isSelected = true;
      selectedFileIds.add(Number(file.id));
      nextSize += Number(file.size || 0);
    } else {
      file.isSelected = false;
    }
  }
  recomputeLoadedGroupSelectedCounts();
  selectedCount.value = selectedFileIds.size;
  selectedSize.value = selectedFileIds.size === totalFileCount.value ? totalFileSize.value : nextSize;
  syncSelectionVersions();
  selectMode.value = true;
};

const selectNoneInCurrentList = () => {
  clearLoadedSelectionFlags();
  resetSelectionSummary();
  groupSelectedCountMap.value = {};
  groupSelectedSizeMap.value = {};
  selectMode.value = true;
};

const invertSelectionInCurrentList = async () => {
  selectedFileIds.clear();
  let nextCount = 0;
  let nextSize = 0;
  for (let i = 0; i < fileList.value.length; i++) {
    const file = fileList.value[i];
    if (!file) continue;
    if (!isRealFileItem(file)) {
      file.isSelected = false;
      continue;
    }
    file.isSelected = !file.isSelected;
    if (file.isSelected) {
      selectedFileIds.add(Number(file.id));
      nextCount++;
      nextSize += Number(file.size || 0);
    }
  }
  recomputeLoadedGroupSelectedCounts();
  selectedCount.value = nextCount;
  selectedSize.value = nextCount === totalFileCount.value ? totalFileSize.value : nextSize;
  syncSelectionVersions();
  selectMode.value = true;
};

const handleSelectMode = (value: any) => {
  if (isScanStreamingMode.value) return;
  keyboardSelectionKeepsPanelClosed.value = false;
  selectMode.value = value;
  if(!selectMode.value) {
    clearLoadedSelectionFlags();
    resetSelectionSummary();
    groupSelectedCountMap.value = {};
    groupSelectedSizeMap.value = {};
  } else {
    showQuickView.value = false;
    stopSlideShow();
    if (config.rightPanel.mode === 'dedup') {
      config.rightPanel.show = false;
    }
  }
};

watch(isMapView, (active) => {
  if (!active) return;
  stopSlideShow();
  if (selectMode.value) handleSelectMode(false);
});

const handleInfoNavigateFolder = (folderPath: string) => {
  const targetFile = fileList.value[selectedItemIndex.value];
  if (!folderPath || !targetFile?.album_id) return;
  enterAlbumPreviewMode(targetFile, folderPath);
};

const FILE_TYPE_IMAGE = 1;
const FILE_TYPE_VIDEO = 2;
const FILE_TYPE_RAW = 4;
const FILE_TYPE_ALL_MASK = FILE_TYPE_IMAGE | FILE_TYPE_VIDEO | FILE_TYPE_RAW;

function hasNonLatinLetters(text: string): boolean {
  return Array.from(text).some(char => /\p{L}/u.test(char) && !/\p{Script=Latin}/u.test(char));
}

function normalizeFileTypeMask(mask: number): number {
  if (!Number.isFinite(mask) || mask <= 0) return 0;
  const normalized = mask & FILE_TYPE_ALL_MASK;
  return normalized === 0 || normalized === FILE_TYPE_ALL_MASK ? 0 : normalized;
}

// An empty grid for a folder: is the folder itself empty on disk? Say so, instead of
// the generic "No files found" (which suggests a filter or a scan problem).
watch(
  () => [contentReady.value, isLoading.value, totalFileCount.value, libConfig.album.folderPath, config.main.sidebarIndex],
  async () => {
    const token = ++folderEmptyProbe;
    isCurrentFolderEmpty.value = false;
    const path = String(libConfig.album.folderPath || '');
    if (!contentReady.value || isLoading.value || totalFileCount.value !== 0) return;
    if (config.main.sidebarIndex !== SIDEBAR.ALBUM || !(Number(libConfig.album.id) > 0) || !path) return;
    if (isCurrentFolderMissing.value || isCurrentFolderExcluded.value) return;
    const empty = await isDirectoryEmpty(path);
    if (token === folderEmptyProbe) isCurrentFolderEmpty.value = empty;
  },
);

const emptyFilesMessage = computed(() => {
  if (isCurrentFolderMissing.value) return localeMsg.value.album.folder_unavailable.title;
  if (isCurrentFolderEmpty.value) return localeMsg.value.tooltip.not_found.folder_empty || 'This folder is empty';
  if (imageSearchError.value) return localeMsg.value.tooltip.not_found.image_search_failed;
  if (imageSearchLanguageUnsupported.value) return localeMsg.value.tooltip.not_found.image_search_language_unsupported;
  // if (currentQuerySource.value === 'collection') {
  //   return `${localeMsg.value.collection.empty_content}`;
  // }
  const notFound = localeMsg.value.tooltip.not_found;
  const mask = normalizeFileTypeMask(Number(config.search.fileType || 0));
  const messageKey = {
    [FILE_TYPE_IMAGE]: 'image_files',
    [FILE_TYPE_VIDEO]: 'video_files',
    [FILE_TYPE_RAW]: 'raw_files',
    [FILE_TYPE_IMAGE | FILE_TYPE_VIDEO]: 'image_video_files',
    [FILE_TYPE_IMAGE | FILE_TYPE_RAW]: 'image_raw_files',
    [FILE_TYPE_VIDEO | FILE_TYPE_RAW]: 'raw_video_files',
  }[mask];

  return (messageKey && notFound[messageKey]) || notFound.files;
});

const emptyFilesHint = computed(() => {
  if (isCurrentFolderMissing.value) return localeMsg.value.album.folder_unavailable.description;
  if (isCurrentFolderEmpty.value) return localeMsg.value.tooltip.not_found.folder_empty_hint || '';
  if (imageSearchError.value) return localeMsg.value.tooltip.not_found.image_search_failed_hint;
  if (imageSearchLanguageUnsupported.value) return localeMsg.value.tooltip.not_found.image_search_language_unsupported_hint;
  if (!showFolderFiles.value) return '';
  const notFound = localeMsg.value.tooltip.not_found;
  if (isCurrentFolderExcluded.value) return notFound.folder_excluded_hint || '';
  if (!config.settings.showSubfolderFiles) return notFound.folder_files_hint || '';
  return '';
});

const statusBarEmptyMessage = computed(() => (
  contentReady.value
  && !isLoading.value
  && !showWelcomeContent.value
  && fileList.value.length === 0
  && totalFileCount.value === 0
    ? (isCurrentFolderEmpty.value ? localeMsg.value.tooltip.not_found.folder_empty : localeMsg.value.tooltip.not_found.files)
    : ''
));

const smartAlbumFileTypeMask = computed(() => {
  if (!isSmartAlbumView.value) return 0;
  const album = getActiveCustomSmartAlbum();
  if (!album) return 0;
  const ftRules = (album.query?.rules || []).filter((r: any) => r.field === 'file_type' && r.operator === 'is');
  return ftRules.reduce((mask: number, r: any) => mask | Number(r.value || 0), 0);
});

const activeFileTypeMask = computed(() =>
  isFixedAiResultView.value
    ? 0
    : isSmartAlbumView.value
    ? smartAlbumFileTypeMask.value
    : Number(config.search.fileType || 0)
);

const fileTypeSelectedValues = computed(() => {
  const mask = normalizeFileTypeMask(activeFileTypeMask.value);
  if (mask === 0) return [0];
  return [FILE_TYPE_IMAGE, FILE_TYPE_RAW, FILE_TYPE_VIDEO].filter(value => (mask & value) === value);
});

const fileTypeSummaryLabel = computed(() => {
  const options = fileTypeOptions.value;
  const mask = normalizeFileTypeMask(activeFileTypeMask.value);
  if (mask === 0) return options[0]?.label || '';

  const labels = [FILE_TYPE_IMAGE, FILE_TYPE_RAW, FILE_TYPE_VIDEO]
    .filter(value => (mask & value) === value)
    .map(value => options.find(option => option.value === value)?.label)
    .filter(Boolean);

  return labels.length > 0 ? labels.join(' + ') : (options[0]?.label || '');
});

const handleFileTypeSelect = (values: any[]) => {
  if (isScanStreamingMode.value) return;
  const nextValues = (Array.isArray(values) ? values : []).map(value => Number(value));
  const hasAll = nextValues.includes(0);
  const mask = hasAll ? 0 : nextValues.reduce((acc, value) => acc | value, 0);
  if (normalizeFileTypeMask(activeFileTypeMask.value) === normalizeFileTypeMask(mask)) return;
  rememberFocusedFileForPresentationRefresh();
  if (isSmartAlbumView.value) {
    const album = getActiveCustomSmartAlbum();
    if (!album) return;
    album.query.rules = (album.query.rules || []).filter((r: any) => r.field !== 'file_type');
    if (mask !== 0) {
      album.query.rules.push({
        id: crypto.randomUUID?.() || `${Date.now()}-${Math.random()}`,
        field: 'file_type',
        operator: 'is',
        value: mask,
      });
    }
    return;
  }
  config.search.fileType = normalizeFileTypeMask(mask);
};

const handleSortTypeSelect = (option: any, extendOption: any) => {
  if (isScanStreamingMode.value) return;
  rememberFocusedFileForPresentationRefresh();
  if (isSmartAlbumView.value) {
    const album = getActiveCustomSmartAlbum();
    if (album) {
      album.sort.type = option;
      album.sort.order = extendOption;
    }
  } else {
    config.search.sortType = option;
    config.search.sortOrder = extendOption;
  }
};

const handleGroupSelect = (optionIndex: any) => {
  if (isScanStreamingMode.value) return;
  rememberFocusedFileForPresentationRefresh();
  const nextGroupBy = Number(groupOptions.value[Number(optionIndex)]?.value ?? GROUP.NONE);
  if (isSmartAlbumView.value) {
    const album = getActiveCustomSmartAlbum();
    if (album) album.group = { ...(album.group || {}), type: nextGroupBy };
  } else {
    config.search.groupBy = nextGroupBy;
  }
};

const toggleInfoPanel = () => {
  checkUnsavedChanges(async () => {
    const preview = getActivePreviewMediaRef();
    const wasPreviewFullScreen = !!preview?.isFullScreen;
    if (wasPreviewFullScreen) {
      await preview.exitPreviewFullScreen();
      // A pending transition or failed window restore must not open a hidden panel.
      if (preview.isFullScreen) return;
    }
    if (isInfoPanelOpen.value && !wasPreviewFullScreen) {
      config.rightPanel.show = false;
      return;
    }
    handleSelectMode(false);
    config.rightPanel.mode = 'info';
    config.rightPanel.show = true;
  });
};

const toggleDedupPanel = () => {
  if (isScanStreamingMode.value) return;
  checkUnsavedChanges(() => {
    if (isDedupPanelOpen.value) {
      config.rightPanel.show = false;
      return;
    }
    void openDedupPanel();
  });
};

async function openDedupPanel() {
  if (!PHOTO_DISCOVERY_ENABLED) return;
  const wasInSelectMode = selectMode.value;
  if (wasInSelectMode) selectMode.value = false;
  disablePreviewModes();
  config.rightPanel.mode = 'dedup';
  config.rightPanel.show = true;

  await nextTick();
  await new Promise<void>(resolve => requestAnimationFrame(() => resolve()));

  if (!wasInSelectMode) return;
  clearLoadedSelectionFlags();
  resetSelectionSummary();
  groupSelectedCountMap.value = {};
  groupSelectedSizeMap.value = {};
}

let dedupNavigationRequestId = 0;

async function resolveGroupedFileIndex(fileId: number): Promise<number | null> {
  if (currentQuerySource.value === 'query') {
    const position = await getGroupedFilePosition(getGroupingQueryParams(), fileId);
    if (position === undefined) return null;
    return Number.isInteger(position) && Number(position) >= 0 ? Number(position) : -1;
  }

  let fileIndexCursor = 0;
  for (const group of groupedTimelineGroups.value) {
    const groupId = String(group.groupId || '');
    const groupCount = Number(group.count || 0);
    if (!groupId || groupCount <= 0) {
      fileIndexCursor += Math.max(0, groupCount);
      continue;
    }
    const ids = await getCachedGroupFileIds(groupId);
    if (!Array.isArray(ids)) return null;
    const groupFileIndex = ids.findIndex((id: number) => Number(id) === Number(fileId));
    if (groupFileIndex >= 0) return fileIndexCursor + groupFileIndex;
    fileIndexCursor += groupCount;
  }
  return -1;
}

async function resolveFileIndexForDedup(fileId: number): Promise<number> {
  const loadedIndex = fileList.value.findIndex(file => Number(file?.id) === Number(fileId));
  if (loadedIndex !== -1) return loadedIndex;

  const position = groupedModeActive.value
    ? await resolveGroupedFileIndex(fileId)
    : await getCurrentQueryFilePosition(fileId);
  if (position === null || position < 0 || position >= totalFileCount.value) {
    return -1;
  }

  const buffer = 200;
  if (groupedModeActive.value) {
    const rowIndex = getGroupedRowIndexForFileIndex(position);
    if (rowIndex < 0) return -1;
    await fetchGroupedRowsRange(rowIndex - buffer, rowIndex + buffer);
    if (!ensureGroupedFileAtIndex(position)) return -1;
  } else {
    await fetchDataRange(position - buffer, position + buffer);
  }

  return isRealFileItem(fileList.value[position]) ? position : -1;
}

const handleDedupSelectFile = (fileId: number) => {
  const requestId = ++dedupNavigationRequestId;
  checkUnsavedChanges(async () => {
    const index = await resolveFileIndexForDedup(fileId);
    if (requestId !== dedupNavigationRequestId) return;
    if (index === -1) return;
    selectedItemIndex.value = index;
    updateSelectedImage(index);
  });
};

const handleDedupPreviewFile = (fileId: number) => {
  const requestId = ++dedupNavigationRequestId;
  checkUnsavedChanges(async () => {
    const index = await resolveFileIndexForDedup(fileId);
    if (requestId !== dedupNavigationRequestId) return;
    if (index === -1) return;
    selectedItemIndex.value = index;
    handleItemDblClicked(index);
  });
};

const handleDedupTrashSelectedDuplicates = (groupKey: string, fileIds: number[], reclaimableBytes: number) => {
  if (!groupKey || !fileIds || fileIds.length === 0) return;
  openTrashMsgbox(reclaimableBytes, groupKey, fileIds);
};

const handleDedupTrashAllDuplicates = (fileCount: number, reclaimableBytes: number) => {
  openAllDuplicatesTrashMsgbox(fileCount, reclaimableBytes);
};

const handleDedupTrashSelectedSimilar = (groupKey: string, fileIds: number[], reclaimableBytes: number) => {
  if (!groupKey || !fileIds || fileIds.length === 0) return;
  openTrashMsgbox(reclaimableBytes, `similar:${groupKey}`, fileIds);
};

const handleDedupCompareSelectedPhotos = (files: any[]) => {
  const photos = files.filter(file => file?.file_type === 1 || file?.file_type === 3);
  if (photos.length < 2) return;
  void openImageViewer(0, true, false, {
    files: photos,
    forceSplitCount: photos.length === 2 ? 2 : 4,
  });
};

// file type options
const fileTypeOptions = computed(() => {
  const options = localeMsg.value.toolbar.filter?.file_type_options || [];
  return [
    { label: options[0] || 'All', value: 0 },
    { label: options[1] || 'Image', value: FILE_TYPE_IMAGE },
    { label: options[2] || 'RAW', value: FILE_TYPE_RAW },
    { label: options[3] || 'Video', value: FILE_TYPE_VIDEO },
  ];
});

// sort type options
const sortOptions = computed(() => {
  return getSelectOptions(localeMsg.value.toolbar.filter?.sort_type_options);
});

const fixedAiSortOptions = computed(() => [{
  label: localeMsg.value.toolbar.filter?.similarity || 'Similarity',
  value: 0,
}]);

const toolbarSortOptions = computed(() =>
  isSimilaritySortedResultView.value ? fixedAiSortOptions.value : sortOptions.value
);

// sort extend options
const sortExtendOptions = computed(() => {
  return getSelectOptions(localeMsg.value.toolbar.filter?.sort_order_options);
});

const toolbarSortExtendOptions = computed(() =>
  isSimilaritySortedResultView.value ? [] : sortExtendOptions.value
);

const groupTypeLabels = computed(() =>
  localeMsg.value.toolbar.filter?.group_type_options || []
);

const groupOptions = computed(() => {
  const options = [{
    label: groupTypeLabels.value[GROUP.NONE] || 'None',
    value: GROUP.NONE,
  }];

  return [
    ...options,
    ...[GROUP.FOLDER, GROUP.FILE_TYPE, GROUP.DAY, GROUP.MONTH, GROUP.QUARTER, GROUP.YEAR, GROUP.RATING, GROUP.CULLING, GROUP.LOCATION, GROUP.CAMERA, GROUP.LENS]
      .map(value => ({ label: groupTypeLabels.value[value], value }))
      .filter(option => option.label),
  ];
});

const fixedAiGroupOptions = computed(() => [{
  label: isSubjectGroupingView.value || tempViewMode.value === 'similar' || tempViewMode.value === 'person'
    ? (groupTypeLabels.value[GROUP.NONE] || 'None')
    : (localeMsg.value.search.matches || 'Matches'),
  value: GROUP.NONE,
}]);

const toolbarGroupOptions = computed(() =>
  isFixedAiResultView.value ? fixedAiGroupOptions.value : groupOptions.value
);

const toolbarGroupIndex = computed(() => {
  if (isFixedAiResultView.value) return 0;
  const value = effectiveGroupBy.value;
  return Math.max(0, toolbarGroupOptions.value.findIndex(option => Number(option.value) === value));
});

const toolbarSortType = computed(() => {
  if (isSimilaritySortedResultView.value) return 0;
  return isSmartAlbumView.value
    ? Number(getActiveCustomSmartAlbum()?.sort?.type ?? 0)
    : Number(config.search.sortType || 0);
});

const toolbarSortOrder = computed(() => (
  isSmartAlbumView.value
    ? Number(getActiveCustomSmartAlbum()?.sort?.order ?? 1)
    : Number(config.search.sortOrder || 0)
));

const isSearchLikeView = computed(() => {
  return !isCollectionPane.value && (
    config.main.sidebarIndex === SIDEBAR.SMART_ALBUM ||
    config.main.sidebarIndex === SIDEBAR.SEARCH ||
    (config.main.sidebarIndex === SIDEBAR.LIBRARY && libConfig.library.item === LIB_ITEM.SUBJECTS)
  );
});

const isAiSearchMode = computed(() =>
  config.main.sidebarIndex === SIDEBAR.SEARCH ||
  (config.main.sidebarIndex === SIDEBAR.LIBRARY && libConfig.library.item === LIB_ITEM.SUBJECTS)
);

const isFixedAiResultView = computed(() =>
  tempViewMode.value === 'person' ||
  isSimilaritySortedResultView.value
);

const isSimilaritySortedResultView = computed(() =>
  tempViewMode.value === 'similar' ||
  (libConfig.activePane !== 'collection' && isAiSearchMode.value)
);

const isSortControlDisabled = computed(() =>
  isFixedAiResultView.value ||
  tempViewMode.value === 'album' ||
  isScanStreamingMode.value
);

const isGroupControlDisabled = computed(() =>
  isFixedAiResultView.value ||
  isRandomSort.value ||
  !isGroupingControlAvailable.value ||
  isScanStreamingMode.value
);

const isSmartAlbumView = computed(() =>
  !isCollectionPane.value && config.main.sidebarIndex === SIDEBAR.SMART_ALBUM
);

const isSmartAlbumSortOverride = computed(() => {
  if (!isSmartAlbumView.value) return false;
  const sort = getActiveCustomSmartAlbum()?.sort;
  return !!sort && (
    Number(sort.type) !== Number(config.search.sortType || 0) ||
    Number(sort.order) !== Number(config.search.sortOrder || 0)
  );
});

const isSmartAlbumGroupOverride = computed(() => {
  if (!isSmartAlbumView.value || isRandomSort.value) return false;
  const group = getActiveCustomSmartAlbum()?.group;
  return !!group && Number(group.type) !== Number(config.search.groupBy ?? GROUP.NONE);
});

// update image when the select file is changed
async function updateSelectedImage(index: number) {
  if(index < 0 || index >= fileList.value.length) return;

  const file = fileList.value[index];
  if (!isRealFileItem(file) || !isInfoPanelOpen.value || !file.has_tags) return;

  // Keep a stable reference because virtual-list slots can be replaced while
  // the tag query is in flight.
  const tags = await getTagsForFile(file.id);
  if (fileList.value[index] === file) {
    file.tags = tags;
  }
}

// click ok in tagging dialog
async function updateFileHasTags(fileStates: Array<{ file_id: number; has_tags: boolean }>) {
  await syncTagStates(fileStates);
  showTaggingDialog.value = false;
}

async function syncTagStates(fileStates: Array<{ file_id: number; has_tags: boolean }>) {
  const filesById = new Map(
    fileList.value
      .filter(file => isRealFileItem(file))
      .map(file => [Number(file.id), file]),
  );
  for (const state of fileStates) {
    const file = filesById.get(Number(state.file_id));
    if (!file) continue;
    file.has_tags = Boolean(state.has_tags);
    file.tags = undefined;
  }

  const activeFile = fileList.value[selectedItemIndex.value];
  const activeState = fileStates.find(state => Number(state.file_id) === Number(activeFile?.id));
  if (activeFile && activeState) {
    activeFile.tags = activeState.has_tags ? ((await getTagsForFile(activeFile.id)) || []) : [];
    syncFileMetaToImageViewer(activeFile.id, {
      has_tags: activeFile.has_tags,
      tags: activeFile.tags,
    });
  }
}

async function handleCollectionsAdded({ fileIds = [], results, removedCollectionIds = [], failed = 0 }: { fileIds?: number[]; results: any[]; removedCollectionIds?: number[]; failed?: number }) {
  showAddToCollectionDialog.value = false;
  const addedFileIds = new Set(results.flatMap(result => result?.addedFileIds || []).map(Number));
  const skippedFileIds = new Set(results.flatMap(result => result?.skippedFileIds || []).map(Number));
  addedFileIds.forEach(fileId => skippedFileIds.delete(fileId));
  if (addedFileIds.size > 0) toast.success(t('collection.added_toast', { count: addedFileIds.size }));
  if (skippedFileIds.size > 0) toast.info(t('collection.already_exists_toast', { count: skippedFileIds.size }));
  if (addedFileIds.size > 0) {
    fileList.value.forEach(file => {
      if (!addedFileIds.has(Number(file?.id))) return;
      file.has_collections = true;
      file.collectionVersion = Number(file.collectionVersion || 0) + 1;
    });
    void tauriEmit('collection-files-dropped', { fileIds: [...addedFileIds] });
  }
  if (removedCollectionIds.length > 0) {
    const removedFileIds = fileIds.map(Number).filter((id: number) => id > 0 && !addedFileIds.has(id));
    for (const fileId of removedFileIds) {
      const collections = await getFileCollections(fileId);
      const hasCollections = Array.isArray(collections) && collections.length > 0;
      const file = fileList.value.find(f => Number(f?.id) === fileId);
      if (!file) continue;
      file.has_collections = hasCollections;
      // Bump even when still in another collection so FileInfo re-fetches the
      // now-shrunk membership list, not just when the badge flips on/off.
      file.collectionVersion = Number(file.collectionVersion || 0) + 1;
    }
  }
  if (currentQuerySource.value === 'collection' && removedCollectionIds.includes(Number(currentCollectionId.value))) {
    const removedIds = new Set(fileIds.map(Number));
    if (groupedModeActive.value) {
      void updateContent(true);
    } else {
      fileList.value = fileList.value.filter(file => !removedIds.has(Number(file.id)));
      totalFileCount.value = fileList.value.length;
      totalFileSize.value = fileList.value.reduce((total, file) => total + Number(file.size || 0), 0);
      selectedItemIndex.value = fileList.value.length > 0 ? Math.min(selectedItemIndex.value, fileList.value.length - 1) : -1;
    }
    void tauriEmit('collection-files-dropped', { collectionId: currentCollectionId.value });
  }
  if (failed > 0) toast.error(t('collection.add_failed_toast', { count: failed }));
}

function handleCollectionDeleted(collectionId: number) {
  if (Number(currentCollectionId.value) === Number(collectionId)) {
    libConfig.activePane = 'main';
    libConfig.collection.selectedId = null;
    config.main.sidebarIndex = SIDEBAR.LIBRARY;
    libConfig.library.item = LIB_ITEM.ALL;
  }
  // Deleting a collection changes has_collections for every file in it, so
  // refresh the file list to clear stale collection badges / membership.
  void tauriEmit('refresh-content');
}

// Helper to yield to main thread
const yieldToMain = () => new Promise(resolve => setTimeout(resolve, 0));

// Track current thumbnail request to enable cancellation when switching folders
let currentThumbRequestId = 0;
// A reconnected album can safely show its existing local thumbnail cache first.
// A later scan/sync remains responsible for detecting files changed while offline.
let trustCachedThumbnailRequestId = -1;

function preserveLoadedThumbnails(files: any[]) {
  const thumbnailsById = new Map<number, string>();
  for (const file of fileList.value || []) {
    const fileId = Number(file?.id || 0);
    if (fileId > 0 && file?.thumbnail) {
      thumbnailsById.set(fileId, file.thumbnail);
    }
  }

  return (files || []).map((file: any) => {
    const fileId = Number(file?.id || 0);
    if (!file?.thumbnail && fileId > 0) {
      const thumbnail = thumbnailsById.get(fileId);
      if (thumbnail) return { ...file, thumbnail };
    }
    return file;
  });
}

// Get the thumbnail for the files (non-blocking, runs in background)
// Automatically cancels when a new request starts (e.g., switching folders)
async function getFileListThumb(files: any[], offset = 0, concurrencyLimit = 4, bustCache = false) {
  // Use current request ID to check for cancellation
  const requestId = currentThumbRequestId;
  const thumbnailSize = config.settings.thumbnailSize;
  const batchSize = Math.max(1, concurrencyLimit);

  const applyThumbToFile = (file: any, thumb: any) => {
    if (!thumb) return;

    if (thumb.error_code === 0 || thumb.error_code === 2) {
      file.thumbnail = getThumbnailDataUrl(thumb, thumbnailPlaceholder, bustCache, thumbnailSize, file.file_path, Number(file.modified_at || 0));
    } else if (thumb.error_code === 1) {
      file.thumbnail = thumbnailPlaceholder;
    }
  };

  const processBatch = async (startIndex: number) => {
    if (requestId !== currentThumbRequestId) return;

    const endIndex = Math.min(startIndex + batchSize, files.length);
    const batchFiles: any[] = [];

    for (let i = startIndex; i < endIndex; i++) {
      const file = files[i];
      if (!file || file.thumbnail) continue;
      if (file.edits) {
        const state = imageEditState(file.edits);
        if (state.revision) {
          file.thumbnail = getLapUrl(file.id, bustCache, thumbnailSize, Number(file.modified_at || 0), file.edits);
          continue;
        }
      }
      // The grid and preloader share the direct indexed URL; do not duplicate photo bytes over IPC.
      // Every tile with an id loads lap://.../thumb/<id> itself (Thumbnail.vue), in every view:
      // Calendar, Library and search sent ~100 base64 get_file_thumbs calls per jump (Build 42).
      if (!bustCache && Number(file.id) > 0 && !(Number(file.face_person_id) > 0)) continue;
      // Face tiles fetch their own small crop via lap://; do not also load whole-photo bytes.
      if (!bustCache && (!isAlbumThumbnailView.value || Number(file.face_person_id) > 0)
          && (isPersonView.value || isPeopleAllQuery()) && config.settings.grid.personFaces !== false
          && !file.rotate && /\.(jpe?g|png|webp)$/i.test(file.file_path || '')
          && Number(file.face_person_id ?? personFaces.personId) > 0) continue;

      const cached = getCachedThumbnailDataUrl(file.id, thumbnailSize);
      if (cached) {
        file.thumbnail = cached;
        continue;
      }

      batchFiles.push(file);
    }

    if (batchFiles.length === 0) return;

    const requests = batchFiles.map((file: any) => ({
      fileId: file.id,
      filePath: file.file_path,
      fileType: file.file_type,
      orientation: file.e_orientation || 0,
      albumId: file.album_id || 0,
    }));

    try {
      const thumbs = await getFileThumbs(
        requests,
        thumbnailSize,
        false,
        requestId === trustCachedThumbnailRequestId,
      );

      if (requestId !== currentThumbRequestId) return;

      for (let j = 0; j < batchFiles.length; j++) {
        applyThumbToFile(batchFiles[j], Array.isArray(thumbs) ? thumbs[j] : null);
      }
    } catch (error) {
      console.log('Error fetching thumbnails:', error);
    }
  };

  const runWithConcurrencyLimit = async (files: any[]) => {
    const queue: Promise<void>[] = [];
    let activeRequests = 0;

    for (let i = offset; i < files.length; i += batchSize) {
      if (requestId !== currentThumbRequestId) {
        console.log(`Thumbnail generation cancelled (request ${requestId} superseded by ${currentThumbRequestId})`);
        return;
      }

      // Wait for a slot to free up before starting a new batch
      while (activeRequests >= concurrencyLimit) {
        await Promise.race(queue);
      }

      const batchPromise = processBatch(i)
        .then(() => {
          queue.splice(queue.indexOf(batchPromise), 1);
          activeRequests--;
        })
        .catch(() => {
          queue.splice(queue.indexOf(batchPromise), 1);
          activeRequests--;
        });

      queue.push(batchPromise);
      activeRequests++;

      // Yield to main thread periodically to keep UI responsive
      if (i > 0 && i % (batchSize * 10) === 0) {
        await yieldToMain();
      }
    }

    // Wait for remaining batches (only if not cancelled)
    if (requestId === currentThumbRequestId && queue.length > 0) {
      await Promise.all(queue);
    }
  };

  return runWithConcurrencyLimit(files);
}

// Open the image viewer window
async function openImageViewer(
  index: number,
  newViewer = false,
  syncFromFileListChange = false,
  options: { rightIndex?: number; forceSplitCount?: 2 | 4; files?: any[] } = {}
) {

  const webViewLabel = 'imageviewer';

  const isCompareRequest = Array.isArray(options.files);
  // Content refreshes are for the normal viewer only. Preserve an active
  // comparison session until the user explicitly opens a normal viewer again.
  if (!isCompareRequest && imageViewerSession.value.mode === 'compare' && !newViewer) return;

  if (isCompareRequest) {
    imageViewerSession.value = {
      mode: 'compare',
      files: options.files!,
    };
  } else {
    imageViewerSession.value = { mode: 'normal' };
  }

  const viewerFiles = isCompareRequest ? options.files! : fileList.value;
  const fileCount = viewerFiles.length;
  const isRealFile = (item: any) => !!item && !item.isPlaceholder && typeof item.id === 'number';
  const getRealFileAt = (targetIndex: number) => {
    if (targetIndex < 0 || targetIndex >= fileCount) return null;
    const file = viewerFiles[targetIndex];
    return isRealFile(file) ? file : null;
  };
  const getNextImageFilePath = (targetIndex: number) => {
    const file = getRealFileAt(targetIndex + 1);
    return file?.file_type === 1 ? file.file_path : '';
  };

  let leftIndex = index;
  let rightIndex = -1;

  if (syncFromFileListChange) {
    if (fileCount === 0) {
      leftIndex = -1;
      rightIndex = -1;
    } else if (fileCount === 1) {
      leftIndex = 0;
      rightIndex = 0;
    } else {
      leftIndex = 0;
      rightIndex = 1;
    }
  }
  if (typeof options.rightIndex === 'number') {
    rightIndex = options.rightIndex;
  }
  const compareSplitCount = options.forceSplitCount;
  const compareMode = typeof compareSplitCount === 'number';
  if (compareSplitCount) {
    if (rightIndex < 0 && fileCount > 0) {
      rightIndex = Math.min(leftIndex + 1, fileCount - 1);
    }
  }

  const leftFile = getRealFileAt(leftIndex);
  const rightFile = getRealFileAt(rightIndex);
  const leftFileId = leftFile ? leftFile.id : 0;
  const rightFileId = rightFile ? rightFile.id : 0;
  const leftNextFilePath = getNextImageFilePath(leftIndex);
  const rightNextFilePath = getNextImageFilePath(rightIndex);
  
  // create a new window if it doesn't exist
  let imageWindow = await WebviewWindow.getByLabel(webViewLabel);
  if (!imageWindow) {
    if (newViewer) {
      const forceSplitParam = compareSplitCount || 0;
      const compareModeParam = compareMode ? 1 : 0;
      imageWindow = new WebviewWindow(webViewLabel, {
        url: `/image-viewer?fileId=${leftFileId}&fileIndex=${leftIndex}&fileCount=${fileCount}&rightFileId=${rightFileId}&rightFileIndex=${rightIndex}&forceSplitCount=${forceSplitParam}&compareFileCount=${compareMode ? fileCount : 0}&compareMode=${compareModeParam}&nextFilePath=${encodeURIComponent(leftNextFilePath)}&rightNextFilePath=${encodeURIComponent(rightNextFilePath)}`,
        title: 'Image Viewer',
        width: 1200,
        height: 800,
        minWidth: 800,
        minHeight: 600,
        resizable: true,
        visible: false, // Start hidden, will show after mount
        transparent: true, // Prevent white flash on show (Tauri 2.x workaround)
        decorations: isMac,
        zoomHotkeysEnabled: true, // Windows WebView2: needed for touchpad pinch-to-zoom
        ...(isMac && {
          titleBarStyle: 'overlay',
          hiddenTitle: true,
          minimizable: true,
        }),
      });

      imageWindow.once('tauri://created', () => {
        isImageViewerWindowOpen.value = true;
        console.log('ImageViewer window created');
        videoRef.value?.pause();  // pause video playing in preview pane
      });

      imageWindow.once('tauri://close-requested', () => {
        isImageViewerWindowOpen.value = false;
        imageWindow?.close();
      });

      imageWindow.once('tauri://error', (e) => {
        console.error('Error creating ImageViewer window:', e);
      });
    }
  } else {    // update the existing window
    isImageViewerWindowOpen.value = true;
    await imageWindow.emit('update-img', { 
      fileId: leftFileId, 
      fileIndex: leftIndex,   // selected file index
      fileCount: fileCount, // total files length
      nextFilePath: leftNextFilePath,
      pane: 'left',
      resetSplit: newViewer,
      compareMode: newViewer ? compareMode : undefined,
      compareFileCount: compareMode ? fileCount : undefined,
      forceSplitCount: compareSplitCount,
      // filePath: encodedFilePath, 
      // nextFilePath: nextEncodedFilePath,
    });

    if (syncFromFileListChange || rightIndex >= 0) {
      await imageWindow.emit('update-img', {
        fileId: rightFileId,
        fileIndex: rightIndex,
        fileCount: fileCount,
        nextFilePath: rightNextFilePath,
        pane: 'right',
      });
    }

    if (compareMode && compareSplitCount === 4) {
      const emitComparisonPane = async (pane: 'bottomLeft' | 'bottomRight', paneIndex: number) => {
        const paneFile = getRealFileAt(paneIndex);
        await imageWindow.emit('update-img', {
          fileId: paneFile?.id || 0,
          fileIndex: paneFile ? paneIndex : -1,
          fileCount,
          nextFilePath: paneFile ? getNextImageFilePath(paneIndex) : '',
          pane,
        });
      };
      await emitComparisonPane('bottomLeft', 2);
      // A three-image comparison intentionally leaves the fourth pane blank.
      await emitComparisonPane('bottomRight', 3);
    }

    if(newViewer) {
      imageWindow.show();
    }
    videoRef.value?.pause();  // pause video playing in preview pane
  }
}

// Push the main-window selection to an open (normal-mode) image viewer, reusing
// the existing update-img channel. Gated on isImageViewerWindowOpen so a
// selection change does no async window lookup when no viewer is open, and it
// re-checks the selection after the await so the latest index wins when the
// user navigates rapidly (out-of-order getByLabel resolutions cannot regress
// the viewer to a stale image).
async function syncSelectionToImageViewer(index: number) {
  if (!isImageViewerWindowOpen.value) return;
  if (imageViewerSession.value.mode !== 'normal') return;
  if (!isRealFileItem(fileList.value[index])) return;
  const imageWindow = await WebviewWindow.getByLabel('imageviewer');
  if (!imageWindow || selectedItemIndex.value !== index) return;
  const file = fileList.value[index];
  const next = fileList.value[index + 1];
  imageWindow.emit('update-img', {
    fileId: file.id,
    fileIndex: index,
    fileCount: fileList.value.length,
    nextFilePath: next && !next.isPlaceholder && next.file_type === 1 ? next.file_path : '',
    pane: 'left',
  });
}

async function openImageEditor(index: number) {
  const file = fileList.value[index];
  const fileId = Number(file?.id || 0);
  if (fileId <= 0 || file.file_type !== 1) return;
  imageEditorSaveAsContexts.set(fileId, getCurrentSaveAsContext(file));
  emit('edit-requested', { file: { ...file },
    searchResults: currentQuerySource.value === 'search' ? fileList.value : undefined, folderQuery: {
    ...currentQueryParams.value,
    searchFolder: getFolderPath(file.file_path), searchAllSubfolders: '',
    searchFileType: 1, searchFileName: '', searchQuery: null, searchTokens: null,
    personId: 0, personSuggestions: false, personIgnored: false, peopleAll: false, foldersAll: false,
    tagId: 0, tagGroupId: 0, rating: -1, cullingFlag: -1, isFavorite: false,
    startDate: 0, endDate: 0, make: '', model: '', lensMake: '', lensModel: '',
    locationAdmin1: '', locationName: '', gpsMinLat: null, gpsMaxLat: null, gpsMinLon: null, gpsMaxLon: null,
  } });
}

const printImageSrc = ref('');
const printImageRef = ref<HTMLImageElement | null>(null);

async function waitForPrintImage() {
  await nextTick();
  const image = printImageRef.value;
  if (!image) throw new Error('Print image element was not rendered');
  if (image.complete) {
    if (image.naturalWidth > 0) return;
    throw new Error('Print image failed to load');
  }

  await new Promise<void>((resolve, reject) => {
    image.addEventListener('load', () => resolve(), { once: true });
    image.addEventListener('error', () => reject(new Error('Print image failed to load')), { once: true });
  });
}

async function printImage(index: number) {
  const selectedFile = fileList.value[index];
  if (!selectedFile?.file_path) return;

  const fileId = Number(selectedFile.id || 0);
  const fileType = Number(selectedFile.file_type || 1);

  try {
    printImageSrc.value = shouldUseBackendPreview(selectedFile.file_path, fileType)
      ? getPreviewUrl(
        fileId,
        selectedFile.file_path,
        false,
        Number(selectedFile.modified_at || 0),
        config.settings.rawThumbnailSource,
      )
      : getAssetSrc(selectedFile.file_path, Number(selectedFile.modified_at || 0));
    await waitForPrintImage();
    // Defer to let the context menu / UI close before the synchronous print dialog opens
    setTimeout(() => {
      window.addEventListener('afterprint', () => {
        printImageSrc.value = '';
      }, { once: true });
      window.print();
    }, 100);
  } catch (error) {
    printImageSrc.value = '';
    console.error('Failed to prepare image for printing:', error);
  }
}

/// Dragging the film strip view splitter
// function startDraggingfilmStripView(event: MouseEvent) {
//   isDraggingFilmStripView.value = true;
//   document.addEventListener('mousemove', handleMouseMove);
//   document.addEventListener('mouseup', stopDragging);
// }

/// Dragging the info panel splitter
function startDraggingInfoPanelSplitter(event: MouseEvent) {
  isDraggingInfoPanel.value = true;
  rightPanelDragStartX.value = event.clientX;
  rightPanelDragStartWidth.value = Number(config.rightPanel.width || 360);
  document.addEventListener('mousemove', handleMouseMove);
  document.addEventListener('mouseup', stopDragging);
}

/// handle mouse move event
function handleMouseMove(event: MouseEvent) {
  if (isDraggingInfoPanel.value) {
    const deltaX = rightPanelDragStartX.value - event.clientX;
    const newWidth = rightPanelDragStartWidth.value + deltaX;
    config.rightPanel.width = clampRightPanelWidth(newWidth);
  }
}

function stopDragging() {
  // isDraggingFilmStripView.value = false;
  isDraggingInfoPanel.value = false;
  rightPanelDragStartX.value = 0;
  rightPanelDragStartWidth.value = 0;
  document.removeEventListener('mousemove', handleMouseMove);
  document.removeEventListener('mouseup', stopDragging);
}

defineExpose({
  openPhotoFolder,
  focusContent: activateContentPane,
  refreshCenteredGridLayout,
});
</script>

<style scoped>
.print-only {
  display: none;
}

@media print {
  @page {
    margin: 0;
  }

  :global(html),
  :global(body) {
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

  :global(body > *:not(.print-only)) {
    display: none !important;
  }

  .print-only {
    position: absolute;
    inset: 0;
    box-sizing: border-box;
    display: grid !important;
    place-items: center;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #fff;
    break-inside: avoid;
  }

  .print-only img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
    object-position: center;
  }
}

.drop-overlay {
  position: absolute;
  inset: 0;
  z-index: 100;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(59, 130, 246, 0.12);
  border: 3px dashed rgba(59, 130, 246, 0.5);
  border-radius: 8px;
  pointer-events: none;
  backdrop-filter: blur(2px);
}

.drop-overlay-content {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  color: rgba(59, 130, 246, 0.9);
  font-size: 1.1rem;
  font-weight: 500;
}
</style>
